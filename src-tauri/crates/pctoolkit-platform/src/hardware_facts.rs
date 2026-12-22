//! Hardware and Windows facts for the Information page.
//!
//! Every source is asked at the same time (see [`crate::wmi`]) and may fail on its own: a broken
//! provider costs its own fields, never the report, and never more than [`TIME_LIMIT`].

use std::sync::mpsc::sync_channel;
use std::time::{Duration, Instant};

use crate::wmi::{self, WmiRow, CIMV2, STORAGE, WMI};
use crate::{read_registry_value, RegistryKeyPath, RegistryRoot, RegistryView};

const TIME_LIMIT: Duration = Duration::from_secs(20);

/// Empty text and zero mean "not reported".
#[derive(Debug, Default)]
pub(crate) struct HwFacts {
    pub cpu_name: String,
    pub cpu_cores: u32,
    pub cpu_threads: u32,
    pub cpu_max_clock_mhz: f64,
    pub cpu_current_clock_mhz: f64,
    pub cpu_l2_kb: u32,
    pub cpu_l3_kb: u32,
    pub cpu_socket: String,
    pub ram_names: Vec<String>,
    pub ram_type: String,
    pub ram_speed: String,
    pub ram_slots_used: u32,
    pub memory_slots_total: u32,
    pub max_memory_gb: f64,
    pub disk_device: String,
    pub disk_type: String,
    pub storage_devices: Vec<String>,
    pub monitors: Vec<String>,
    pub gpu_name: String,
    pub board_product: String,
    pub board_manufacturer: String,
    pub board_version: String,
    pub chipset: String,
    pub bios_version: String,
    pub bios_manufacturer: String,
    pub bios_date: String,
    pub system_model: String,
    pub os_edition: String,
    pub os_version: String,
    pub os_build: String,
    pub os_experience: String,
    pub power_supply_name: String,
    pub power_supplies: Vec<String>,
    pub batteries: Vec<String>,
    pub power_plan: String,
    pub ac_line_status: String,
}

pub(crate) fn collect() -> HwFacts {
    let deadline = Instant::now() + TIME_LIMIT;
    let cpu = wmi::start(
        CIMV2,
        "Win32_Processor",
        &[
            "Name",
            "NumberOfCores",
            "NumberOfLogicalProcessors",
            "MaxClockSpeed",
            "CurrentClockSpeed",
            "L2CacheSize",
            "L3CacheSize",
            "SocketDesignation",
        ],
    );
    let system = wmi::start(CIMV2, "Win32_ComputerSystem", &["Model"]);
    let board = wmi::start(CIMV2, "Win32_BaseBoard", &["Product", "Manufacturer", "Version"]);
    let bios = wmi::start(CIMV2, "Win32_BIOS", &["SMBIOSBIOSVersion", "Manufacturer", "ReleaseDate"]);
    let memory_board = wmi::start(CIMV2, "Win32_PhysicalMemoryArray", &["MemoryDevices", "MaxCapacity"]);
    let memory = wmi::start(
        CIMV2,
        "Win32_PhysicalMemory",
        &["PartNumber", "Manufacturer", "SMBIOSMemoryType", "ConfiguredClockSpeed", "Speed"],
    );
    let drives = wmi::start(CIMV2, "Win32_DiskDrive", &["Index", "Model", "Size"]);
    let physical_disks = wmi::start(STORAGE, "MSFT_PhysicalDisk", &["DeviceId", "MediaType", "BusType"]);
    let devices = wmi::start(CIMV2, "Win32_PnPEntity", &["Name"]);
    let graphics = wmi::start(CIMV2, "Win32_VideoController", &["Name"]);
    let monitor_ids = wmi::start(WMI, "WmiMonitorID", &["InstanceName", "UserFriendlyName", "ManufacturerName"]);
    let desktop_monitors = wmi::start(CIMV2, "Win32_DesktopMonitor", &["Name", "MonitorManufacturer"]);
    let batteries = wmi::start(CIMV2, "Win32_Battery", &["Name", "EstimatedChargeRemaining"]);
    let experience = in_background(imp::experience_pack_version);
    let plan = in_background(imp::active_power_plan);

    let rows = |pending: wmi::Pending| pending.wait(deadline, &|| false).unwrap_or_default();
    let first = |pending: wmi::Pending| rows(pending).into_iter().next().unwrap_or_default();
    let mut facts = HwFacts::default();

    let cpu = first(cpu);
    facts.cpu_name = cpu.text("Name");
    facts.cpu_cores = count(&cpu, "NumberOfCores");
    facts.cpu_threads = count(&cpu, "NumberOfLogicalProcessors");
    facts.cpu_max_clock_mhz = f64::from(count(&cpu, "MaxClockSpeed"));
    facts.cpu_current_clock_mhz = f64::from(count(&cpu, "CurrentClockSpeed"));
    facts.cpu_l2_kb = count(&cpu, "L2CacheSize");
    facts.cpu_l3_kb = count(&cpu, "L3CacheSize");
    facts.cpu_socket = cpu.text("SocketDesignation");

    facts.system_model = first(system).text("Model");
    let board = first(board);
    facts.board_product = board.text("Product");
    facts.board_manufacturer = board.text("Manufacturer");
    facts.board_version = board.text("Version");
    let bios = first(bios);
    facts.bios_version = bios.text("SMBIOSBIOSVersion");
    facts.bios_manufacturer = bios.text("Manufacturer");
    facts.bios_date = date(&bios.text("ReleaseDate"));

    let memory_board = first(memory_board);
    facts.memory_slots_total = count(&memory_board, "MemoryDevices");
    // Reported in KB.
    facts.max_memory_gb = (f64::from(count(&memory_board, "MaxCapacity")) / (1024.0 * 1024.0)).round();
    apply_memory_modules(&mut facts, &rows(memory));

    let drives = rows(drives);
    facts.storage_devices = drives
        .iter()
        .map(|d| format!("{} - {} GB", d.text("Model"), decimal_gb(d.int("Size").unwrap_or(0))))
        .collect();
    let system_letter = system_drive_letter();
    let system_disk = crate::disk_health::volume_disk_number(system_letter);
    let drive = drives
        .iter()
        .find(|d| system_disk.is_some() && d.int("Index") == system_disk.map(i64::from))
        .or_else(|| drives.first());
    if let Some(drive) = drive {
        facts.disk_device = drive.text("Model");
        let physical = rows(physical_disks);
        let physical = physical.iter().find(|p| p.int("DeviceId").is_some() && p.int("DeviceId") == drive.int("Index"));
        facts.disk_type = disk_type(
            &facts.disk_device,
            physical.and_then(|p| p.int("BusType")),
            physical.and_then(|p| p.int("MediaType")),
            crate::disk_health::volume_incurs_seek_penalty(system_letter),
        )
        .to_string();
    }

    let devices: Vec<String> = rows(devices).iter().map(|d| d.text("Name")).filter(|n| !n.is_empty()).collect();
    facts.chipset = chipset(&devices);
    facts.power_supplies = power_supplies(&devices);
    facts.power_supply_name = facts.power_supplies.first().cloned().unwrap_or_default();

    facts.gpu_name = rows(graphics)
        .iter()
        .map(|g| g.text("Name"))
        .find(|name| !name.is_empty() && !name.contains("Microsoft Basic"))
        .unwrap_or_default();
    facts.monitors = monitors(&rows(monitor_ids), &rows(desktop_monitors), &imp::screens());

    facts.batteries = rows(batteries)
        .iter()
        .map(|b| {
            let name = Some(b.text("Name")).filter(|n| !n.is_empty()).unwrap_or_else(|| "Battery".into());
            match b.int("EstimatedChargeRemaining") {
                Some(percent) => format!("{name}, {percent}%"),
                None => name,
            }
        })
        .collect();
    facts.ac_line_status = match (facts.batteries.is_empty(), imp::on_mains_power()) {
        (true, _) => "Online (no battery device)",
        (false, Some(true)) => "Online (AC power)",
        (false, Some(false)) => "Offline (on battery)",
        (false, None) => "",
    }
    .to_string();

    let left = |deadline: Instant| deadline.saturating_duration_since(Instant::now());
    facts.power_plan = plan.recv_timeout(left(deadline)).ok().flatten().unwrap_or_default();
    facts.os_experience = experience
        .recv_timeout(left(deadline))
        .ok()
        .flatten()
        .map(|version| format!("Windows Feature Experience Pack {version}"))
        .unwrap_or_default();
    apply_windows_version(&mut facts);
    facts
}

fn in_background<T: Send + 'static>(work: fn() -> T) -> std::sync::mpsc::Receiver<T> {
    let (answer, waiting) = sync_channel(1);
    // A thread that cannot be started drops `answer`, which ends the wait at once.
    let _ = std::thread::Builder::new().spawn(move || {
        let _ = answer.send(work());
    });
    waiting
}

/// Unsigned 32-bit properties arrive as signed numbers.
fn count(row: &WmiRow, name: &str) -> u32 {
    row.int(name).map_or(0, |v| v as u32)
}

/// `yyyymmddHHMMSS.ffffff+zzz` to `mm/dd/yyyy`.
fn date(cim: &str) -> String {
    match (cim.get(0..4), cim.get(4..6), cim.get(6..8)) {
        (Some(y), Some(m), Some(d)) if cim[..8].bytes().all(|b| b.is_ascii_digit()) => format!("{m}/{d}/{y}"),
        _ => String::new(),
    }
}

/// Binary GB with at most one decimal ("238.5", "500").
fn decimal_gb(bytes: i64) -> String {
    let text = format!("{:.1}", bytes as f64 / (1024.0 * 1024.0 * 1024.0));
    text.strip_suffix(".0").map(str::to_string).unwrap_or(text)
}

fn apply_memory_modules(facts: &mut HwFacts, modules: &[WmiRow]) {
    facts.ram_slots_used = modules.len() as u32;
    for module in modules {
        let name = [module.text("PartNumber"), module.text("Manufacturer")].into_iter().find(|n| !n.is_empty());
        if let Some(name) = name {
            if !facts.ram_names.contains(&name) {
                facts.ram_names.push(name);
            }
        }
        if let Some(kind) = memory_type(module.int("SMBIOSMemoryType").unwrap_or(0)) {
            facts.ram_type = kind.to_string();
        }
        let speed = ["ConfiguredClockSpeed", "Speed"].into_iter().map(|n| count(module, n)).find(|v| *v > 0);
        if let Some(mhz) = speed {
            facts.ram_speed = format!("{mhz} MHz");
        }
    }
}

/// SMBIOS "Memory Device - Type" values.
fn memory_type(code: i64) -> Option<&'static str> {
    Some(match code {
        20 => "DDR",
        21 | 22 => "DDR2",
        24 => "DDR3",
        26 => "DDR4",
        27 => "LPDDR",
        28 => "LPDDR2",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => return None,
    })
}

/// Windows leaves the media type open for some drives and controllers, so the model name and the
/// seek penalty (only spinning disks have one) fill the gap.
fn disk_type(model: &str, bus: Option<i64>, media: Option<i64>, seek_penalty: Option<bool>) -> &'static str {
    const BUS_NVME: i64 = 17;
    let model = model.to_ascii_uppercase();
    match media {
        _ if bus == Some(BUS_NVME) || model.contains("NVME") => "NVMe SSD",
        Some(4) => "SSD",
        Some(3) => "HDD",
        _ if model.contains("SSD") => "SSD",
        _ => match seek_penalty {
            Some(true) => "HDD",
            Some(false) => "SSD",
            None => "",
        },
    }
}

/// Only a device that names the chipset counts. With Microsoft's own drivers no device does, and
/// a "Standard SATA AHCI Controller" is not an answer to the question.
fn chipset(devices: &[String]) -> String {
    ["Chipset", "PCH"]
        .into_iter()
        .find_map(|word| devices.iter().find(|name| has_word(name, word)))
        .cloned()
        .unwrap_or_default()
}

fn power_supplies(devices: &[String]) -> Vec<String> {
    const WORDS: [&str; 6] = ["Power Supply", "PSU", "UPS", "AC Adapter", "Charger", "Power Adapter"];
    let mut found: Vec<String> = Vec::new();
    for name in devices {
        let internal = name.starts_with("Root") || name.starts_with("ACPI");
        if !internal && WORDS.iter().any(|word| has_word(name, word)) && !found.contains(name) {
            found.push(name.clone());
        }
    }
    found
}

/// Case-insensitive, and not inside another word ("UPS" is not in "Groups").
fn has_word(text: &str, word: &str) -> bool {
    let text = text.to_lowercase();
    let word = word.to_lowercase();
    text.match_indices(&word).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + word.len()..].chars().next();
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// One screen of the desktop and the monitors that show it.
#[derive(Debug, Clone, Default)]
struct Screen {
    /// Monitor instance names in the form WMI uses (`DISPLAY\XMI34B1\4&25ac426b&1&UID198171`).
    monitors: Vec<String>,
    width: u32,
    height: u32,
    primary: bool,
}

impl Screen {
    fn text(&self) -> String {
        format!("{}x{}{}", self.width, self.height, if self.primary { " (Primary)" } else { "" })
    }
}

/// "Name | Maker | 3440x1440 (Primary)". The parts are split again by the page.
fn monitors(ids: &[WmiRow], desktop: &[WmiRow], screens: &[Screen]) -> Vec<String> {
    let known = |text: String, otherwise: String| if text.is_empty() { otherwise } else { text };
    let mut named: Vec<(String, Option<&Screen>)> = ids
        .iter()
        .enumerate()
        .map(|(n, row)| {
            let instance = row.text("InstanceName").to_lowercase();
            let screen = screens
                .iter()
                .find(|s| s.monitors.iter().any(|m| instance.starts_with(&m.to_lowercase())))
                .or_else(|| screens.first().filter(|_| screens.len() == 1 && ids.len() == 1));
            let name = known(row.wide_text("UserFriendlyName"), format!("Monitor {}", n + 1));
            (format!("{name} | {}", known(row.wide_text("ManufacturerName"), "Unknown".into())), screen)
        })
        .collect();
    if named.is_empty() {
        // These rows do not say which screen they belong to, so the order has to do.
        named = desktop
            .iter()
            .filter(|row| !row.text("Name").is_empty())
            .enumerate()
            .map(|(n, row)| {
                let maker = known(row.text("MonitorManufacturer"), "Unknown".into());
                (format!("{} | {maker}", row.text("Name")), screens.get(n))
            })
            .collect();
    }
    if named.is_empty() {
        return screens.iter().map(|s| format!("Display | {}", s.text())).collect();
    }
    named
        .into_iter()
        .map(|(name, screen)| match screen {
            Some(screen) => format!("{name} | {}", screen.text()),
            None => name,
        })
        .collect()
}

fn system_drive_letter() -> char {
    std::env::var("SystemDrive")
        .ok()
        .and_then(|drive| drive.chars().next())
        .filter(char::is_ascii_alphabetic)
        .map_or('C', |letter| letter.to_ascii_uppercase())
}

fn apply_windows_version(facts: &mut HwFacts) {
    let key = RegistryKeyPath::new(
        RegistryRoot::LocalMachine,
        RegistryView::Native64,
        r"SOFTWARE\Microsoft\Windows NT\CurrentVersion",
    );
    let value = |name: &str| read_registry_value(&key, name).map(|v| v.trim().to_string()).unwrap_or_default();
    let build = value("CurrentBuild");
    facts.os_edition = edition_name(&value("ProductName"), build.parse().unwrap_or(0));
    facts.os_version = [value("DisplayVersion"), value("ReleaseId")].into_iter().find(|v| !v.is_empty()).unwrap_or_default();
    let revision = value("UBR");
    facts.os_build = if revision.is_empty() { build } else { format!("{build}.{revision}") };
}

/// Windows 11 still calls itself "Windows 10" in this value; the build number tells them apart.
fn edition_name(product: &str, build: u32) -> String {
    const FIRST_WINDOWS_11_BUILD: u32 = 22_000;
    if build >= FIRST_WINDOWS_11_BUILD {
        product.replacen("Windows 10", "Windows 11", 1)
    } else {
        product.to_string()
    }
}

#[cfg(windows)]
mod imp {
    use super::Screen;
    use windows::core::{GUID, HSTRING, PCWSTR};
    use windows::Management::Deployment::PackageManager;
    use windows::Win32::Foundation::{LocalFree, ERROR_SUCCESS, HLOCAL};
    use windows::Win32::Graphics::Gdi::{
        EnumDisplayDevicesW, EnumDisplaySettingsW, DEVMODEW, DISPLAY_DEVICEW, DISPLAY_DEVICE_ATTACHED_TO_DESKTOP,
        DISPLAY_DEVICE_PRIMARY_DEVICE, ENUM_CURRENT_SETTINGS,
    };
    use windows::Win32::System::Power::{
        GetSystemPowerStatus, PowerGetActiveScheme, PowerReadFriendlyName, SYSTEM_POWER_STATUS,
    };
    use windows::Win32::UI::WindowsAndMessaging::EDD_GET_DEVICE_INTERFACE_NAME;

    fn display_devices(parent: PCWSTR, flags: u32) -> Vec<DISPLAY_DEVICEW> {
        let mut out = Vec::new();
        loop {
            let mut device = DISPLAY_DEVICEW { cb: std::mem::size_of::<DISPLAY_DEVICEW>() as u32, ..Default::default() };
            if !unsafe { EnumDisplayDevicesW(parent, out.len() as u32, &mut device, flags) }.as_bool() {
                return out;
            }
            out.push(device);
        }
    }

    /// Sizes come from the display mode, so they are real pixels whatever the scaling is.
    pub(super) fn screens() -> Vec<Screen> {
        let mut out = Vec::new();
        for adapter in display_devices(PCWSTR::null(), 0) {
            if (adapter.StateFlags & DISPLAY_DEVICE_ATTACHED_TO_DESKTOP).0 == 0 {
                continue;
            }
            let name = PCWSTR(adapter.DeviceName.as_ptr());
            let mut mode = DEVMODEW { dmSize: std::mem::size_of::<DEVMODEW>() as u16, ..Default::default() };
            if !unsafe { EnumDisplaySettingsW(name, ENUM_CURRENT_SETTINGS, &mut mode) }.as_bool() {
                continue;
            }
            out.push(Screen {
                monitors: display_devices(name, EDD_GET_DEVICE_INTERFACE_NAME)
                    .iter()
                    .filter_map(|monitor| instance_name(&monitor.DeviceID))
                    .collect(),
                width: mode.dmPelsWidth,
                height: mode.dmPelsHeight,
                primary: (adapter.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE).0 != 0,
            });
        }
        out
    }

    /// `\\?\DISPLAY#XMI34B1#4&25ac426b&1&UID198171#{guid}` to `DISPLAY\XMI34B1\4&25ac426b&1&UID198171`.
    fn instance_name(interface: &[u16]) -> Option<String> {
        let end = interface.iter().position(|c| *c == 0).unwrap_or(interface.len());
        let text = String::from_utf16_lossy(&interface[..end]);
        let (device, _class) = text.strip_prefix(r"\\?\")?.rsplit_once('#')?;
        Some(device.replace('#', "\\"))
    }

    pub(super) fn active_power_plan() -> Option<String> {
        unsafe {
            let mut scheme: *mut GUID = std::ptr::null_mut();
            if PowerGetActiveScheme(None, &mut scheme) != ERROR_SUCCESS || scheme.is_null() {
                return None;
            }
            let mut buffer = [0u8; 1024];
            let mut size = buffer.len() as u32;
            let status =
                PowerReadFriendlyName(None, Some(scheme), None, None, Some(buffer.as_mut_ptr()), &mut size);
            let _ = LocalFree(Some(HLOCAL(scheme as *mut _)));
            if status != ERROR_SUCCESS {
                return None;
            }
            let units: Vec<u16> = buffer[..(size as usize).min(buffer.len())]
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .take_while(|c| *c != 0)
                .collect();
            Some(String::from_utf16_lossy(&units).trim().to_string()).filter(|name| !name.is_empty())
        }
    }

    pub(super) fn on_mains_power() -> Option<bool> {
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut status) }.ok()?;
        match status.ACLineStatus {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    /// The version Windows itself shows under Settings, About. It belongs to a system package.
    pub(super) fn experience_pack_version() -> Option<String> {
        const FAMILY: &str = "MicrosoftWindows.Client.CBS_cw5n1h2txyewy";
        let _com = crate::com::ComScope::multi_threaded();
        // An empty SID means the current user, which needs no administrator rights.
        let packages = PackageManager::new()
            .ok()?
            .FindPackagesByUserSecurityIdPackageFamilyName(&HSTRING::new(), &HSTRING::from(FAMILY))
            .ok()?;
        let version = packages.into_iter().next()?.Id().ok()?.Version().ok()?;
        Some(format!("{}.{}.{}.{}", version.Major, version.Minor, version.Build, version.Revision))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn interface_names_become_instance_names() {
            let text = r"\\?\DISPLAY#XMI34B1#4&25ac426b&1&UID198171#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}";
            let mut wide: Vec<u16> = text.encode_utf16().collect();
            wide.extend([0, 0]);
            assert_eq!(instance_name(&wide).as_deref(), Some(r"DISPLAY\XMI34B1\4&25ac426b&1&UID198171"));
            assert_eq!(instance_name(&[0]), None);
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn screens() -> Vec<super::Screen> {
        Vec::new()
    }
    pub(super) fn active_power_plan() -> Option<String> {
        None
    }
    pub(super) fn on_mains_power() -> Option<bool> {
        None
    }
    pub(super) fn experience_pack_version() -> Option<String> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wmi::WmiValue::{Int, List, Text};

    fn wide(text: &str) -> crate::wmi::WmiValue {
        List(text.encode_utf16().map(i64::from).chain([0, 0]).collect())
    }

    fn screen(monitor: &str, width: u32, primary: bool) -> Screen {
        Screen { monitors: vec![monitor.into()], width, height: 1440, primary }
    }

    #[test]
    fn sizes_dates_and_editions_read_like_windows_shows_them() {
        assert_eq!(decimal_gb(256_052_966_400), "238.5");
        assert_eq!(decimal_gb(500 * 1024 * 1024 * 1024), "500");
        assert_eq!(date("20251112000000.000000+000"), "11/12/2025");
        assert_eq!(date(""), "");
        assert_eq!(edition_name("Windows 10 Pro", 26_100), "Windows 11 Pro");
        assert_eq!(edition_name("Windows 10 Pro", 19_045), "Windows 10 Pro");
    }

    #[test]
    fn disk_type_prefers_what_windows_knows() {
        assert_eq!(disk_type("Samsung SSD 970 EVO", Some(17), Some(4), Some(false)), "NVMe SSD");
        assert_eq!(disk_type("GIGABYTE G3NVMEV2256G", None, None, None), "NVMe SSD");
        assert_eq!(disk_type("WDC WD10EZEX", Some(11), Some(3), Some(true)), "HDD");
        assert_eq!(disk_type("CT500MX500", Some(11), Some(4), Some(false)), "SSD");
        assert_eq!(disk_type("RAID volume", Some(8), Some(0), Some(true)), "HDD");
        assert_eq!(disk_type("RAID volume", Some(8), Some(0), None), "");
    }

    #[test]
    fn only_real_chipset_and_power_names_are_used() {
        let devices: Vec<String> = [
            "Standard SATA AHCI Controller",
            "Intel(R) 300 Series Chipset Family SATA AHCI Controller",
            "Remote Groups Service",
            "ACPI Power Supply",
            "APC Back-UPS 650",
            "APC Back-UPS 650",
        ]
        .map(String::from)
        .to_vec();
        assert_eq!(chipset(&devices), devices[1]);
        assert_eq!(chipset(&devices[..1]), "");
        assert_eq!(power_supplies(&devices), ["APC Back-UPS 650"]);
    }

    #[test]
    fn every_monitor_gets_the_size_of_its_own_screen() {
        let id = |instance: &str, name: &str| {
            WmiRow(vec![
                ("InstanceName", Text(instance.into())),
                ("UserFriendlyName", wide(name)),
                ("ManufacturerName", wide("DEL")),
            ])
        };
        // WMI lists them in another order than the desktop does.
        let ids = [id(r"DISPLAY\DEL2\5&1&UID2_0", "Right"), id(r"DISPLAY\DEL1\5&1&UID1_0", "")];
        let screens = [screen(r"DISPLAY\DEL1\5&1&uid1", 2560, true), screen(r"DISPLAY\DEL2\5&1&uid2", 1920, false)];
        assert_eq!(
            monitors(&ids, &[], &screens),
            ["Right | DEL | 1920x1440", "Monitor 2 | DEL | 2560x1440 (Primary)"]
        );
        assert_eq!(monitors(&[], &[], &screens[..1]), ["Display | 2560x1440 (Primary)"]);
    }

    #[test]
    fn memory_modules_are_merged() {
        let module = |part: &str, configured: i64| {
            WmiRow(vec![
                ("PartNumber", Text(part.into())),
                ("Manufacturer", Text("Maker".into())),
                ("SMBIOSMemoryType", Int(26)),
                ("ConfiguredClockSpeed", Int(configured)),
                ("Speed", Int(3200)),
            ])
        };
        let mut facts = HwFacts::default();
        apply_memory_modules(&mut facts, &[module("A ", 2133), module("A", 2133), module("", 0)]);
        assert_eq!(facts.ram_names, ["A", "Maker"]);
        assert_eq!((facts.ram_slots_used, facts.ram_type.as_str()), (3, "DDR4"));
        assert_eq!(facts.ram_speed, "3200 MHz");
    }
}
