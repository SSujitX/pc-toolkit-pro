use serde::Serialize;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};
use sysinfo::System;

use crate::gpu::{sample_nvidia, GpuSample};
use crate::{PlatformError, PlatformResult};

/// One persistent sampler: CPU usage needs prior samples to diff against, so a
/// fresh `System` per poll would always report ~0%. A single instance also
/// avoids per-second reallocation on the titlebar/tray polling path.
fn shared_system() -> &'static Mutex<System> {
    static SYSTEM: OnceLock<Mutex<System>> = OnceLock::new();
    SYSTEM.get_or_init(|| Mutex::new(System::new()))
}

/// Busy and total processor time since Windows started.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CpuTimes {
    busy: u64,
    total: u64,
}

/// Busy share of the time between two samples, 0..=100.
fn cpu_load(earlier: CpuTimes, later: CpuTimes) -> f32 {
    let total = later.total.saturating_sub(earlier.total);
    if total == 0 {
        return 0.0;
    }
    let busy = later.busy.saturating_sub(earlier.busy);
    (busy as f64 / total as f64 * 100.0).clamp(0.0, 100.0) as f32
}

/// Processor load since the previous call. The first call has nothing to compare with, so it
/// measures a short moment itself instead of reporting a made-up number.
fn cpu_usage() -> f32 {
    const FIRST_SAMPLE: Duration = Duration::from_millis(120);
    static PREVIOUS: Mutex<Option<CpuTimes>> = Mutex::new(None);
    let mut previous = PREVIOUS.lock().unwrap_or_else(|p| p.into_inner());
    let earlier = previous.or_else(|| {
        let first = imp::cpu_times();
        std::thread::sleep(FIRST_SAMPLE);
        first
    });
    let later = imp::cpu_times();
    *previous = later;
    match (earlier, later) {
        (Some(earlier), Some(later)) => cpu_load(earlier, later),
        // More than 64 processors: the performance counters see all processor groups.
        _ => {
            let mut sys = shared_system().lock().unwrap_or_else(|p| p.into_inner());
            sys.refresh_cpu_usage();
            sys.global_cpu_usage()
        }
    }
}

const GPU_REFRESH: Duration = Duration::from_secs(5);
/// Most PCs have no NVIDIA driver; it can still be installed while the app runs.
const GPU_ABSENT_RECHECK: Duration = Duration::from_secs(600);

struct GpuCache {
    checked: Option<Instant>,
    refreshing: bool,
    sample: Option<GpuSample>,
}

impl GpuCache {
    fn due(&self, now: Instant) -> bool {
        let pause = if self.sample.is_some() { GPU_REFRESH } else { GPU_ABSENT_RECHECK };
        !self.refreshing && self.checked.is_none_or(|at| now.saturating_duration_since(at) >= pause)
    }
}

/// The newest known graphics sample. `nvidia-smi` can take a second or more, so it runs on its own
/// thread and never holds up the titlebar; the next poll picks the result up.
fn latest_gpu_sample() -> Option<GpuSample> {
    static CACHE: Mutex<GpuCache> = Mutex::new(GpuCache { checked: None, refreshing: false, sample: None });
    let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
    if cache.due(Instant::now()) {
        let started = std::thread::Builder::new().name("gpu-sample".into()).spawn(|| {
            let sample = sample_nvidia().ok();
            let mut cache = CACHE.lock().unwrap_or_else(|p| p.into_inner());
            *cache = GpuCache { checked: Some(Instant::now()), refreshing: false, sample };
        });
        cache.refreshing = started.is_ok();
    }
    cache.sample.clone()
}

fn system_drive_mount() -> String {
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".to_string());
    format!("{}\\", drive.trim_end_matches('\\'))
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MonitorSample {
    pub cpu: f32,
    pub memory_percent: f32,
    pub memory_used: u64,
    pub memory_total: u64,
    pub disk_percent: f32,
    pub disk_used: u64,
    pub disk_total: u64,
    pub uptime_seconds: u64,
    pub os_label: String,
    pub gpu_available: bool,
    pub gpu_utilization: Option<f32>,
    pub gpu_memory_used: Option<u64>,
    pub gpu_memory_total: Option<u64>,
    pub gpu_temperature: Option<f32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OsLabel {
    pub label: String,
}

pub fn sample_monitor() -> PlatformResult<MonitorSample> {
    let cpu = cpu_usage();

    // Same Win32 source as the Memory page (Task Manager / WMC / IObit semantics).
    let (memory_total, memory_used, memory_percent) = match crate::memory::memory_stats() {
        Ok(stats) => (
            stats.physical_total,
            stats.physical_used,
            stats.physical_load_percent,
        ),
        Err(_) => {
            let mut sys = shared_system()
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            sys.refresh_memory();
            let memory_total = sys.total_memory();
            let memory_used = sys.used_memory();
            let memory_percent = if memory_total == 0 {
                0.0
            } else {
                (memory_used as f64 / memory_total as f64 * 100.0) as f32
            };
            (memory_total, memory_used, memory_percent)
        }
    };

    let (disk_total, disk_used) = imp::volume_usage(&system_drive_mount()).unwrap_or((0, 0));
    let disk_percent = if disk_total == 0 {
        0.0
    } else {
        (disk_used as f64 / disk_total as f64 * 100.0) as f32
    };

    let uptime_seconds = System::uptime();
    let os_label = format!(
        "{} {}",
        System::name().unwrap_or_else(|| "Windows".into()),
        System::os_version().unwrap_or_default()
    );

    let gpu = latest_gpu_sample();
    Ok(MonitorSample {
        cpu,
        memory_percent,
        memory_used,
        memory_total,
        disk_percent,
        disk_used,
        disk_total,
        uptime_seconds,
        os_label,
        gpu_available: gpu.is_some(),
        gpu_utilization: gpu.as_ref().map(|g| g.utilization),
        gpu_memory_used: gpu.as_ref().map(|g| g.memory_used),
        gpu_memory_total: gpu.as_ref().map(|g| g.memory_total),
        gpu_temperature: gpu.as_ref().map(|g| g.temperature),
    })
}

#[allow(dead_code)]
pub fn boot_time_unix() -> u64 {
    0
}

/// Whether this process runs with an elevated token.
///
/// Reads `TokenElevation` from the process token instead of probing a privileged
/// command (`net session` fails when the LanmanServer service is stopped, which made
/// an elevated instance believe it was not elevated). Elevation cannot change during
/// a process lifetime, so the first answer is cached.
pub fn is_user_admin() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    *ELEVATED.get_or_init(process_token_is_elevated)
}

#[cfg(windows)]
fn process_token_is_elevated() -> bool {
    use windows::Win32::Foundation::{CloseHandle, HANDLE};
    use windows::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut elevation = TOKEN_ELEVATION::default();
        let mut len = 0u32;
        let ok = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut _ as *mut core::ffi::c_void),
            std::mem::size_of::<TOKEN_ELEVATION>() as u32,
            &mut len,
        )
        .is_ok();
        let _ = CloseHandle(token);
        ok && elevation.TokenIsElevated != 0
    }
}

#[cfg(not(windows))]
fn process_token_is_elevated() -> bool {
    false
}

pub fn require_admin() -> PlatformResult<()> {
    if is_user_admin() {
        Ok(())
    } else {
        Err(PlatformError::PermissionDenied)
    }
}

#[cfg(windows)]
mod imp {
    use super::CpuTimes;
    use windows::core::HSTRING;
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW;
    use windows::Win32::System::Threading::{GetActiveProcessorGroupCount, GetSystemTimes};

    /// `None` when Windows splits the processors into groups, because this call then only covers
    /// the group of the calling thread.
    pub(super) fn cpu_times() -> Option<CpuTimes> {
        let ticks = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
        let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
        unsafe {
            if GetActiveProcessorGroupCount() != 1 {
                return None;
            }
            GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()?;
        }
        // Kernel time includes idle time.
        let total = ticks(kernel) + ticks(user);
        Some(CpuTimes { busy: total.saturating_sub(ticks(idle)), total })
    }

    /// Total and used bytes of one volume. Only that volume is asked, so an empty card reader or
    /// a sleeping USB disk cannot delay the answer.
    pub(super) fn volume_usage(root: &str) -> Option<(u64, u64)> {
        let (mut available, mut total) = (0u64, 0u64);
        unsafe { GetDiskFreeSpaceExW(&HSTRING::from(root), Some(&mut available), Some(&mut total), None) }.ok()?;
        Some((total, total.saturating_sub(available)))
    }
}

#[cfg(not(windows))]
mod imp {
    pub(super) fn cpu_times() -> Option<super::CpuTimes> {
        None
    }
    pub(super) fn volume_usage(_root: &str) -> Option<(u64, u64)> {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_is_the_busy_share_between_two_samples() {
        let at = |busy, total| CpuTimes { busy, total };
        assert_eq!(cpu_load(at(100, 1_000), at(150, 1_200)), 25.0);
        assert_eq!(cpu_load(at(100, 1_000), at(100, 1_000)), 0.0);
        // Counters that step back (sleep, clock change) never give a load outside 0..=100.
        assert_eq!(cpu_load(at(500, 1_000), at(400, 1_100)), 0.0);
        assert_eq!(cpu_load(at(0, 1_000), at(900, 1_100)), 100.0);
    }

    #[test]
    fn graphics_are_asked_again_only_when_due() {
        let now = Instant::now();
        let sample = GpuSample { name: "GPU".into(), utilization: 1.0, memory_used: 0, memory_total: 0, temperature: 40.0 };
        let mut cache = GpuCache { checked: None, refreshing: false, sample: None };
        assert!(cache.due(now));
        cache.checked = Some(now);
        assert!(!cache.due(now + GPU_REFRESH));
        assert!(cache.due(now + GPU_ABSENT_RECHECK));
        cache.sample = Some(sample);
        assert!(cache.due(now + GPU_REFRESH));
        cache.refreshing = true;
        assert!(!cache.due(now + GPU_ABSENT_RECHECK));
    }

    #[cfg(windows)]
    #[test]
    fn the_first_snapshot_already_has_real_numbers() {
        let sample = sample_monitor().unwrap();
        assert!((0.0..=100.0).contains(&sample.cpu));
        assert!(sample.disk_total > sample.disk_used && sample.disk_used > 0);
    }
}
