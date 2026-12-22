//! The one way this crate enters COM.
//!
//! COM unloads its libraries when the last apartment of the process is left. Parallel scans enter
//! and leave apartments on many threads at the same time, so that moment can come while another
//! thread is still running code in one of those libraries, and the process then crashes with an
//! access violation. The app's main window keeps an apartment open and hides this, but a scan must
//! not depend on a window. The first scope therefore keeps COM loaded until the process ends,
//! which also saves loading the same libraries again for every call.

use std::marker::PhantomData;
use std::sync::OnceLock;

use windows::Win32::System::Com::{
    CoIncrementMTAUsage, CoInitializeEx, CoUninitialize, COINIT, COINIT_APARTMENTTHREADED, COINIT_MULTITHREADED,
};

/// Balanced COM initialisation of the calling thread.
pub(crate) struct ComScope {
    owned: bool,
    /// The scope must be dropped on the thread that entered it.
    _thread: PhantomData<*const ()>,
}

impl ComScope {
    pub(crate) fn single_threaded() -> Self {
        Self::enter(COINIT_APARTMENTTHREADED)
    }

    pub(crate) fn multi_threaded() -> Self {
        Self::enter(COINIT_MULTITHREADED)
    }

    /// False when the thread already belongs to the other kind of apartment
    /// (`RPC_E_CHANGED_MODE`). COM can still be used there, but the scope does not own it.
    pub(crate) fn owned(&self) -> bool {
        self.owned
    }

    fn enter(kind: COINIT) -> Self {
        keep_loaded();
        // S_OK and S_FALSE both have to be balanced by one CoUninitialize.
        Self { owned: unsafe { CoInitializeEx(None, kind) }.is_ok(), _thread: PhantomData }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.owned {
            unsafe { CoUninitialize() };
        }
    }
}

/// Never released on purpose: see the module comment.
fn keep_loaded() {
    static KEPT: OnceLock<()> = OnceLock::new();
    KEPT.get_or_init(|| {
        let _ = unsafe { CoIncrementMTAUsage() };
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::{CoGetApartmentType, APTTYPE, APTTYPEQUALIFIER};

    fn in_an_apartment() -> bool {
        let mut kind = APTTYPE::default();
        let mut qualifier = APTTYPEQUALIFIER::default();
        unsafe { CoGetApartmentType(&mut kind, &mut qualifier) }.is_ok()
    }

    #[test]
    fn com_stays_loaded_after_the_last_scope_ends() {
        std::thread::spawn(|| {
            drop(ComScope::multi_threaded());
            // Without the process-wide hold this thread would be outside COM again here.
            assert!(in_an_apartment());
        })
        .join()
        .unwrap();
    }

    #[test]
    fn a_scope_of_the_other_kind_does_not_end_the_outer_one() {
        std::thread::spawn(|| {
            let outer = ComScope::single_threaded();
            assert!(outer.owned());
            let inner = ComScope::multi_threaded();
            assert!(!inner.owned());
            drop(inner);
            assert!(ComScope::single_threaded().owned());
        })
        .join()
        .unwrap();
    }
}
