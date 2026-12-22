//! Read-only WMI queries without PowerShell.
//!
//! Starting PowerShell alone costs about a second, and a script asks one question after the other.
//! Here every question runs on its own thread, so a set of them takes as long as the slowest one.
//!
//! WMI can hang for minutes when its repository or a driver's provider is broken, and nothing can
//! interrupt it from outside. The thread that asks is therefore separate from the one that waits:
//! [`Pending::wait`] always returns at its deadline, and an abandoned thread ends with the query.

use std::sync::mpsc::{sync_channel, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

pub(crate) const CIMV2: &str = r"root\cimv2";
pub(crate) const WMI: &str = r"root\wmi";
pub(crate) const STORAGE: &str = r"root\Microsoft\Windows\Storage";

/// How often a waiting caller looks at its cancel flag.
const CANCEL_POLL: Duration = Duration::from_millis(50);

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum WmiValue {
    Empty,
    Int(i64),
    Text(String),
    List(Vec<i64>),
}

/// The requested properties of one instance, in the order they were asked for.
#[derive(Debug, Clone, Default)]
pub(crate) struct WmiRow(pub(crate) Vec<(&'static str, WmiValue)>);

impl WmiRow {
    fn value(&self, name: &str) -> &WmiValue {
        self.0.iter().find(|(n, _)| *n == name).map_or(&WmiValue::Empty, |(_, v)| v)
    }

    /// Trimmed text; empty when the property is missing.
    pub(crate) fn text(&self, name: &str) -> String {
        match self.value(name) {
            WmiValue::Text(text) => text.trim().to_string(),
            WmiValue::Int(number) => number.to_string(),
            _ => String::new(),
        }
    }

    /// WMI hands out 64-bit integers as text, so both forms are accepted.
    pub(crate) fn int(&self, name: &str) -> Option<i64> {
        match self.value(name) {
            WmiValue::Int(number) => Some(*number),
            WmiValue::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }

    pub(crate) fn list(&self, name: &str) -> &[i64] {
        match self.value(name) {
            WmiValue::List(values) => values,
            _ => &[],
        }
    }

    /// Text stored as a zero-padded array of UTF-16 units (monitor names).
    pub(crate) fn wide_text(&self, name: &str) -> String {
        let units: Vec<u16> =
            self.list(name).iter().filter_map(|v| u16::try_from(*v).ok()).filter(|v| *v != 0).collect();
        String::from_utf16_lossy(&units).trim().to_string()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WmiFailure {
    Timeout,
    Cancelled,
    /// WMI refused or could not answer (service stopped, class unknown, access denied).
    Failed,
}

/// A query that is already running on its own thread.
pub(crate) struct Pending(Receiver<Result<Vec<WmiRow>, WmiFailure>>);

/// Ask for `properties` of every instance of `class`. Naming the properties matters: some of the
/// others are measured on demand (the processor's load takes WMI more than a second).
pub(crate) fn start(
    namespace: &'static str,
    class: &'static str,
    properties: &'static [&'static str],
) -> Pending {
    let (answer, waiting) = sync_channel(1);
    let spawned = std::thread::Builder::new().name("wmi-query".into()).spawn({
        let answer = answer.clone();
        move || {
            let _ = answer.send(imp::query(namespace, class, properties));
        }
    });
    if spawned.is_err() {
        let _ = answer.send(Err(WmiFailure::Failed));
    }
    Pending(waiting)
}

impl Pending {
    pub(crate) fn wait(self, deadline: Instant, should_cancel: &dyn Fn() -> bool) -> Result<Vec<WmiRow>, WmiFailure> {
        loop {
            if should_cancel() {
                return Err(WmiFailure::Cancelled);
            }
            let left = deadline.saturating_duration_since(Instant::now());
            match self.0.recv_timeout(left.min(CANCEL_POLL)) {
                Ok(result) => return result,
                Err(RecvTimeoutError::Timeout) if left.is_zero() => return Err(WmiFailure::Timeout),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(WmiFailure::Failed),
            }
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::{WmiFailure, WmiRow, WmiValue};
    use crate::com::ComScope;
    use windows::core::{BSTR, HSTRING, PCWSTR};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
        RPC_C_IMP_LEVEL_IMPERSONATE, SAFEARRAY,
    };
    use windows::Win32::System::Ole::{SafeArrayGetElement, SafeArrayGetLBound, SafeArrayGetUBound};
    use windows::Win32::System::Variant::{
        VARENUM, VARIANT, VT_ARRAY, VT_BOOL, VT_BSTR, VT_I1, VT_I2, VT_I4, VT_UI1, VT_UI2, VT_UI4,
    };
    use windows::Win32::System::Wmi::{
        IWbemClassObject, IWbemLocator, WbemLocator, WBEM_FLAG_CONNECT_USE_MAX_WAIT, WBEM_FLAG_FORWARD_ONLY,
        WBEM_FLAG_RETURN_IMMEDIATELY, WBEM_INFINITE,
    };

    const RPC_C_AUTHN_WINNT: u32 = 10;
    const RPC_C_AUTHZ_NONE: u32 = 0;

    pub(super) fn query(
        namespace: &str,
        class: &str,
        properties: &'static [&'static str],
    ) -> Result<Vec<WmiRow>, WmiFailure> {
        let _com = ComScope::multi_threaded();
        rows(namespace, class, properties).map_err(|_| WmiFailure::Failed)
    }

    fn rows(namespace: &str, class: &str, properties: &'static [&'static str]) -> windows::core::Result<Vec<WmiRow>> {
        let names: Vec<HSTRING> = properties.iter().map(|p| HSTRING::from(*p)).collect();
        let wql = format!("SELECT {} FROM {class}", properties.join(", "));
        let mut out = Vec::new();
        unsafe {
            let locator: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER)?;
            let empty = BSTR::new();
            let services = locator.ConnectServer(
                &BSTR::from(namespace),
                &empty,
                &empty,
                &empty,
                WBEM_FLAG_CONNECT_USE_MAX_WAIT.0,
                &empty,
                None,
            )?;
            // Providers act as the caller; the default level would only let them identify it.
            CoSetProxyBlanket(
                &services,
                RPC_C_AUTHN_WINNT,
                RPC_C_AUTHZ_NONE,
                PCWSTR::null(),
                RPC_C_AUTHN_LEVEL_CALL,
                RPC_C_IMP_LEVEL_IMPERSONATE,
                None,
                EOAC_NONE,
            )?;
            let found = services.ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from(wql),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )?;
            loop {
                let mut object: [Option<IWbemClassObject>; 1] = [None];
                let mut count = 0u32;
                // Errors of a semi-synchronous query (unknown class, access denied) arrive here.
                found.Next(WBEM_INFINITE, &mut object, &mut count).ok()?;
                let [Some(object)] = object else { break };
                let values = properties.iter().zip(&names).map(|(property, name)| {
                    let mut value = VARIANT::default();
                    let read = object.Get(name, 0, &mut value, None, None);
                    (*property, if read.is_ok() { convert(&value) } else { WmiValue::Empty })
                });
                out.push(WmiRow(values.collect()));
            }
        }
        Ok(out)
    }

    fn convert(value: &VARIANT) -> WmiValue {
        // The union member that is read is the one named by the type tag.
        unsafe {
            let inner = &value.Anonymous.Anonymous;
            let data = &inner.Anonymous;
            match inner.vt {
                VT_BSTR => WmiValue::Text(data.bstrVal.to_string()),
                VT_I4 => WmiValue::Int(i64::from(data.lVal)),
                VT_UI4 => WmiValue::Int(i64::from(data.ulVal)),
                VT_I2 => WmiValue::Int(i64::from(data.iVal)),
                VT_UI2 => WmiValue::Int(i64::from(data.uiVal)),
                VT_I1 => WmiValue::Int(i64::from(data.cVal)),
                VT_UI1 => WmiValue::Int(i64::from(data.bVal)),
                VT_BOOL => WmiValue::Int(i64::from(data.boolVal.as_bool())),
                kind if kind.0 & VT_ARRAY.0 != 0 => integers(data.parray, VARENUM(kind.0 & !VT_ARRAY.0)),
                _ => WmiValue::Empty,
            }
        }
    }

    /// WMI widens small integers, so every integer array arrives with 1-, 2- or 4-byte elements.
    unsafe fn integers(array: *mut SAFEARRAY, kind: VARENUM) -> WmiValue {
        if array.is_null() || ![VT_I4, VT_UI4, VT_I2, VT_UI2, VT_UI1].contains(&kind) {
            return WmiValue::Empty;
        }
        let (Ok(first), Ok(last)) = (SafeArrayGetLBound(array, 1), SafeArrayGetUBound(array, 1)) else {
            return WmiValue::Empty;
        };
        let mut out = Vec::new();
        for index in first..=last {
            // Large enough for every element type accepted above; little-endian, zero-extended.
            let mut element = 0u32;
            if SafeArrayGetElement(array, &index, &mut element as *mut u32 as *mut _).is_ok() {
                out.push(i64::from(element));
            }
        }
        WmiValue::List(out)
    }
}

#[cfg(not(windows))]
mod imp {
    use super::{WmiFailure, WmiRow};
    pub(super) fn query(_: &str, _: &str, _: &'static [&'static str]) -> Result<Vec<WmiRow>, WmiFailure> {
        Err(WmiFailure::Failed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(values: Vec<(&'static str, WmiValue)>) -> WmiRow {
        WmiRow(values)
    }

    #[test]
    fn numbers_are_read_from_both_forms() {
        let r = row(vec![
            ("Size", WmiValue::Text("256052966400".into())),
            ("Index", WmiValue::Int(0)),
            ("Model", WmiValue::Text("  Disk ".into())),
        ]);
        assert_eq!(r.int("Size"), Some(256_052_966_400));
        assert_eq!(r.int("Index"), Some(0));
        assert_eq!(r.int("Model"), None);
        assert_eq!(r.int("Missing"), None);
        assert_eq!(r.text("Model"), "Disk");
        assert_eq!(r.text("Missing"), "");
    }

    #[test]
    fn padded_unit_arrays_become_text() {
        let mut units: Vec<i64> = "DELL U2720Q".encode_utf16().map(i64::from).collect();
        units.extend([0; 5]);
        assert_eq!(row(vec![("Name", WmiValue::List(units))]).wide_text("Name"), "DELL U2720Q");
        assert_eq!(row(Vec::new()).wide_text("Name"), "");
    }

    #[test]
    fn a_query_that_never_answers_is_given_up() {
        let (_kept_open, waiting) = sync_channel(1);
        let started = Instant::now();
        let result = Pending(waiting).wait(started + Duration::from_millis(120), &|| false);
        assert_eq!(result.unwrap_err(), WmiFailure::Timeout);
        assert!(started.elapsed() < Duration::from_secs(5));

        let (_kept_open, waiting) = sync_channel(1);
        let result = Pending(waiting).wait(Instant::now() + Duration::from_secs(60), &|| true);
        assert_eq!(result.unwrap_err(), WmiFailure::Cancelled);
    }

    #[cfg(windows)]
    #[test]
    fn windows_answers_and_an_unknown_class_is_a_failure() {
        let deadline = Instant::now() + Duration::from_secs(60);
        let system = start(CIMV2, "Win32_OperatingSystem", &["Caption", "BuildNumber"]);
        let unknown = start(CIMV2, "Win32_NoSuchClass", &["Name"]);
        let rows = system.wait(deadline, &|| false).unwrap();
        assert!(rows[0].text("Caption").contains("Windows"));
        assert!(rows[0].int("BuildNumber").unwrap() > 9_000);
        assert_eq!(unknown.wait(deadline, &|| false).unwrap_err(), WmiFailure::Failed);
    }
}
