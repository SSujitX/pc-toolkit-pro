//! Physical/virtual memory stats and area-based optimization (Windows).
//!
//! Reimplements known Windows memory-list / cache operations from public docs and
//! observed behavior of similar tools. Does **not** copy GPL source.
//! Areas that lack privilege or OS support are skipped with an honest outcome.

use std::time::Instant;

use serde::{Deserialize, Serialize};

use crate::{PlatformError, PlatformResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum MemoryArea {
    CombinedPageList,
    ModifiedFileCache,
    ModifiedPageList,
    RegistryCache,
    StandbyList,
    StandbyListLowPriority,
    SystemFileCache,
    WorkingSet,
}

impl MemoryArea {
    pub const ALL: [MemoryArea; 8] = [
        MemoryArea::WorkingSet,
        MemoryArea::SystemFileCache,
        MemoryArea::ModifiedPageList,
        MemoryArea::StandbyList,
        MemoryArea::StandbyListLowPriority,
        MemoryArea::CombinedPageList,
        MemoryArea::RegistryCache,
        MemoryArea::ModifiedFileCache,
    ];

    /// Deterministic optimize order (spec).
    pub const OPTIMIZE_ORDER: [MemoryArea; 8] = [
        MemoryArea::WorkingSet,
        MemoryArea::SystemFileCache,
        MemoryArea::ModifiedPageList,
        MemoryArea::StandbyList,
        MemoryArea::StandbyListLowPriority,
        MemoryArea::CombinedPageList,
        MemoryArea::RegistryCache,
        MemoryArea::ModifiedFileCache,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            MemoryArea::CombinedPageList => "combinedPageList",
            MemoryArea::ModifiedFileCache => "modifiedFileCache",
            MemoryArea::ModifiedPageList => "modifiedPageList",
            MemoryArea::RegistryCache => "registryCache",
            MemoryArea::StandbyList => "standbyList",
            MemoryArea::StandbyListLowPriority => "standbyListLowPriority",
            MemoryArea::SystemFileCache => "systemFileCache",
            MemoryArea::WorkingSet => "workingSet",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryStats {
    pub physical_total: u64,
    pub physical_avail: u64,
    pub physical_used: u64,
    pub physical_load_percent: f32,
    pub virtual_total: u64,
    pub virtual_avail: u64,
    pub virtual_used: u64,
    pub virtual_load_percent: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum AreaStatus {
    Ok,
    Skipped,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AreaOutcome {
    pub id: MemoryArea,
    pub status: AreaStatus,
    /// Stable codes: skippedNeedAdmin | skippedUnsupportedOs | failed | cancelled
    pub detail: Option<String>,
    /// How long this area took. Areas can overlap, so the sum may exceed the whole run.
    #[serde(default)]
    pub elapsed_ms: u64,
}

/// Areas that only write to the drive and need nothing from the other steps. They run next to the
/// memory-list steps, which have to keep their order.
const INDEPENDENT_AREAS: [MemoryArea; 2] = [MemoryArea::RegistryCache, MemoryArea::ModifiedFileCache];

/// Runs every area of `ordered` with `run` and returns the outcomes in the same order. `run` gives
/// the status and its code. A cancel takes effect before the next step; a step that already
/// started finishes and reports what it did.
fn run_areas(
    ordered: &[MemoryArea],
    run: &(dyn Fn(MemoryArea) -> (AreaStatus, Option<String>) + Sync),
    on_progress: &mut dyn FnMut(usize, usize, MemoryArea),
    should_cancel: &mut dyn FnMut() -> bool,
) -> Vec<AreaOutcome> {
    let timed = |area: MemoryArea| {
        let started = Instant::now();
        let (status, detail) = run(area);
        AreaOutcome { id: area, status, detail, elapsed_ms: started.elapsed().as_millis() as u64 }
    };
    let cancelled = |area: MemoryArea| AreaOutcome {
        id: area,
        status: AreaStatus::Skipped,
        detail: Some("cancelled".into()),
        elapsed_ms: 0,
    };
    if should_cancel() {
        return ordered.iter().copied().map(cancelled).collect();
    }
    let total = ordered.len();
    let mut step = 0;
    let mut outcomes = Vec::with_capacity(total);
    std::thread::scope(|scope| {
        let independent: Vec<_> = ordered
            .iter()
            .copied()
            .filter(|area| INDEPENDENT_AREAS.contains(area))
            .map(|area| (area, scope.spawn(move || timed(area))))
            .collect();
        for area in ordered.iter().copied().filter(|area| !INDEPENDENT_AREAS.contains(area)) {
            if should_cancel() {
                outcomes.push(cancelled(area));
                continue;
            }
            step += 1;
            on_progress(step, total, area);
            outcomes.push(timed(area));
        }
        for (area, running) in independent {
            step += 1;
            on_progress(step, total, area);
            outcomes.push(running.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic)));
        }
    });
    outcomes.sort_by_key(|outcome| ordered.iter().position(|area| *area == outcome.id));
    outcomes
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryOptimizeResult {
    pub free_before: u64,
    pub free_after: u64,
    pub freed_bytes: u64,
    /// True when the process token could enable profile/quota privileges (typically admin).
    pub admin_optimizations: bool,
    pub areas: Vec<AreaOutcome>,
}

/// Sort selected areas into optimize order; standby mutex already resolved by caller.
pub fn ordered_areas(selected: &[MemoryArea]) -> Vec<MemoryArea> {
    MemoryArea::OPTIMIZE_ORDER
        .iter()
        .copied()
        .filter(|a| selected.contains(a))
        .collect()
}

pub fn free_physical_memory_bytes() -> u64 {
    memory_stats()
        .map(|s| s.physical_avail)
        .unwrap_or(0)
}

pub fn memory_stats() -> PlatformResult<MemoryStats> {
    #[cfg(windows)]
    {
        return windows_impl::memory_stats();
    }
    #[cfg(not(windows))]
    {
        Err(PlatformError::Unsupported)
    }
}

/// Optimize selected areas. Cooperative cancel between areas.
pub fn optimize_memory_areas(
    areas: &[MemoryArea],
    mut on_progress: impl FnMut(usize, usize, MemoryArea),
    mut should_cancel: impl FnMut() -> bool,
) -> PlatformResult<MemoryOptimizeResult> {
    #[cfg(windows)]
    {
        return windows_impl::optimize_memory_areas(areas, &mut on_progress, &mut should_cancel);
    }
    #[cfg(not(windows))]
    {
        let _ = (areas, &mut on_progress, &mut should_cancel);
        Err(PlatformError::Unsupported)
    }
}

/// Backward-compatible entry: default areas (all except low-priority standby).
pub fn optimize_memory() -> PlatformResult<MemoryOptimizeResult> {
    let defaults: Vec<MemoryArea> = MemoryArea::ALL
        .iter()
        .copied()
        .filter(|a| *a != MemoryArea::StandbyListLowPriority)
        .collect();
    optimize_memory_areas(&defaults, |_, _, _| {}, || false)
}

#[cfg(windows)]
mod windows_impl {
    use super::*;
    use std::mem::{size_of, zeroed};
    use std::ptr;

    use windows::core::PCWSTR;
    use windows::Win32::Foundation::{
        CloseHandle, GetLastError, SetLastError, ERROR_NOT_ALL_ASSIGNED, GENERIC_READ, HANDLE,
        WIN32_ERROR,
    };
    use windows::Win32::Security::{
        AdjustTokenPrivileges, LookupPrivilegeValueW, LUID_AND_ATTRIBUTES, SE_PRIVILEGE_ENABLED,
        TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
    };
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FlushFileBuffers, FILE_FLAG_NO_BUFFERING, FILE_SHARE_READ, FILE_SHARE_WRITE,
        OPEN_EXISTING,
    };
    use windows::Win32::System::ProcessStatus::{GetPerformanceInfo, PERFORMANCE_INFORMATION};
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

    const SYSTEM_FILE_CACHE_INFORMATION: u32 = 21;
    const SYSTEM_MEMORY_LIST_INFORMATION: u32 = 80;
    const SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION: u32 = 130;
    const SYSTEM_REGISTRY_RECONCILIATION_INFORMATION: u32 = 155;

    const MEMORY_EMPTY_WORKING_SETS: u32 = 2;
    const MEMORY_FLUSH_MODIFIED_LIST: u32 = 3;
    const MEMORY_PURGE_STANDBY_LIST: u32 = 4;
    const MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST: u32 = 5;

    /// NTSTATUS STATUS_PRIVILEGE_NOT_HELD
    const STATUS_PRIVILEGE_NOT_HELD: i32 = -1073741727; // 0xC0000061


    #[link(name = "ntdll")]
    extern "system" {
        fn NtSetSystemInformation(
            system_information_class: u32,
            system_information: *mut core::ffi::c_void,
            system_information_length: u32,
        ) -> i32;
    }

    #[repr(C)]
    struct MemoryCombineInformationEx {
        handle: isize,
        pages_combined: usize,
        flags: i64,
    }

    #[repr(C)]
    struct SystemFileCacheInformation64 {
        current_size: i64,
        peak_size: i64,
        page_fault_count: i64,
        minimum_working_set: i64,
        maximum_working_set: i64,
        current_size_including_transition_in_pages: i64,
        peak_size_including_transition_in_pages: i64,
        transition_repurpose_count: i64,
        flags: i64,
    }

    /// Physical numbers follow Task Manager / RAM-cleaner semantics: "available"
    /// counts the standby + free + zeroed page lists (`GetPerformanceInfo`).
    /// `dwMemoryLoad` (GlobalMemoryStatusEx) treats standby cache as used, so it
    /// reads visibly higher than Task Manager whenever Windows caches pages in
    /// standby. GlobalMemoryStatusEx remains the source for virtual (commit)
    /// stats and the fallback if `GetPerformanceInfo` fails.
    pub fn memory_stats() -> PlatformResult<MemoryStats> {
        unsafe {
            let mut status: MEMORYSTATUSEX = zeroed();
            status.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
            GlobalMemoryStatusEx(&mut status)
                .map_err(|e| PlatformError::OperationFailed(e.to_string()))?;

            let (physical_total, physical_avail) = match physical_available_via_performance_info() {
                Some((total, avail)) => (total, avail),
                None => (status.ullTotalPhys, status.ullAvailPhys),
            };
            let physical_used = physical_total.saturating_sub(physical_avail);
            let physical_load_percent = if physical_total == 0 {
                0.0
            } else {
                (physical_used as f64 / physical_total as f64 * 100.0) as f32
            };

            let virtual_total = status.ullTotalPageFile;
            let virtual_avail = status.ullAvailPageFile;
            let virtual_used = virtual_total.saturating_sub(virtual_avail);
            let virtual_load_percent = if virtual_total == 0 {
                0.0
            } else {
                (virtual_used as f64 / virtual_total as f64 * 100.0) as f32
            };

            Ok(MemoryStats {
                physical_total,
                physical_avail,
                physical_used,
                physical_load_percent,
                virtual_total,
                virtual_avail,
                virtual_used,
                virtual_load_percent,
            })
        }
    }

    /// `(total, available)` bytes from `GetPerformanceInfo`, or `None` when the
    /// call fails. Available = standby + free + zeroed lists — the same
    /// definition Task Manager uses for its "In use / Available" split.
    fn physical_available_via_performance_info() -> Option<(u64, u64)> {
        unsafe {
            let mut info = PERFORMANCE_INFORMATION::default();
            GetPerformanceInfo(&mut info, size_of::<PERFORMANCE_INFORMATION>() as u32).ok()?;
            if info.PhysicalTotal == 0 || info.PageSize == 0 {
                return None;
            }
            let page = info.PageSize as u64;
            let total = info.PhysicalTotal as u64 * page;
            let available = (info.PhysicalAvailable as u64).min(info.PhysicalTotal as u64) * page;
            Some((total, available))
        }
    }

    pub fn optimize_memory_areas(
        areas: &[MemoryArea],
        on_progress: &mut dyn FnMut(usize, usize, MemoryArea),
        should_cancel: &mut dyn FnMut() -> bool,
    ) -> PlatformResult<MemoryOptimizeResult> {
        let free_before = memory_stats().map(|s| s.physical_avail).unwrap_or(0);
        let profile_ok = enable_privilege("SeProfileSingleProcessPrivilege");
        let quota_ok = enable_privilege("SeIncreaseQuotaPrivilege");
        let elevated = profile_ok || quota_ok || crate::monitor::is_user_admin();

        // Always trim our own working set (safe, no special privilege).
        trim_current_working_set();

        let ordered = ordered_areas(areas);
        let outcomes =
            run_areas(&ordered, &|area| run_area(area, profile_ok, quota_ok), on_progress, should_cancel);

        // Brief settle so free-RAM delta is measurable.
        std::thread::sleep(std::time::Duration::from_millis(400));
        let free_after = memory_stats().map(|s| s.physical_avail).unwrap_or(free_before);
        let freed_bytes = free_after.saturating_sub(free_before);

        Ok(MemoryOptimizeResult {
            free_before,
            free_after,
            freed_bytes,
            admin_optimizations: elevated,
            areas: outcomes,
        })
    }

    fn run_area(area: MemoryArea, profile_ok: bool, quota_ok: bool) -> (AreaStatus, Option<String>) {
        let result = match area {
            MemoryArea::WorkingSet => {
                if profile_ok {
                    nt_memory_list_command(MEMORY_EMPTY_WORKING_SETS)
                } else {
                    // Own-process trim already ran; system-wide EmptyWorkingSets needs admin.
                    Err("skippedNeedAdmin")
                }
            }
            MemoryArea::SystemFileCache => {
                if !quota_ok {
                    Err("skippedNeedAdmin")
                } else {
                    optimize_system_file_cache()
                }
            }
            MemoryArea::ModifiedPageList => {
                if !profile_ok {
                    Err("skippedNeedAdmin")
                } else {
                    nt_memory_list_command(MEMORY_FLUSH_MODIFIED_LIST)
                }
            }
            MemoryArea::StandbyList => {
                if !profile_ok {
                    Err("skippedNeedAdmin")
                } else {
                    nt_memory_list_command(MEMORY_PURGE_STANDBY_LIST)
                }
            }
            MemoryArea::StandbyListLowPriority => {
                if !profile_ok {
                    Err("skippedNeedAdmin")
                } else {
                    nt_memory_list_command(MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST)
                }
            }
            MemoryArea::CombinedPageList => {
                if !profile_ok {
                    Err("skippedNeedAdmin")
                } else {
                    optimize_combined_page_list()
                }
            }
            MemoryArea::RegistryCache => optimize_registry_cache(),
            MemoryArea::ModifiedFileCache => optimize_modified_file_cache(),
        };

        match result {
            Ok(()) => (AreaStatus::Ok, None),
            Err(code) if code == "skippedNeedAdmin" || code == "skippedUnsupportedOs" => {
                (AreaStatus::Skipped, Some(code.into()))
            }
            Err(code) => (AreaStatus::Failed, Some(code.into())),
        }
    }

    fn map_nt_status(status: i32) -> Result<(), &'static str> {
        if status == 0 {
            Ok(())
        } else if status == STATUS_PRIVILEGE_NOT_HELD {
            Err("skippedNeedAdmin")
        } else {
            Err("failed")
        }
    }

    fn nt_memory_list_command(command: u32) -> Result<(), &'static str> {
        unsafe {
            let mut cmd = command;
            let status = NtSetSystemInformation(
                SYSTEM_MEMORY_LIST_INFORMATION,
                &mut cmd as *mut u32 as *mut _,
                size_of::<u32>() as u32,
            );
            map_nt_status(status)
        }
    }

    fn optimize_combined_page_list() -> Result<(), &'static str> {
        unsafe {
            let mut info = MemoryCombineInformationEx {
                handle: 0,
                pages_combined: 0,
                flags: 0,
            };
            let status = NtSetSystemInformation(
                SYSTEM_COMBINE_PHYSICAL_MEMORY_INFORMATION,
                &mut info as *mut _ as *mut _,
                size_of::<MemoryCombineInformationEx>() as u32,
            );
            map_nt_status(status)
        }
    }

    fn optimize_registry_cache() -> Result<(), &'static str> {
        unsafe {
            let status = NtSetSystemInformation(
                SYSTEM_REGISTRY_RECONCILIATION_INFORMATION,
                ptr::null_mut(),
                0,
            );
            map_nt_status(status)
        }
    }

    fn optimize_system_file_cache() -> Result<(), &'static str> {
        unsafe {
            let mut info: SystemFileCacheInformation64 = zeroed();
            info.minimum_working_set = -1;
            info.maximum_working_set = -1;
            let status = NtSetSystemInformation(
                SYSTEM_FILE_CACHE_INFORMATION,
                &mut info as *mut _ as *mut _,
                size_of::<SystemFileCacheInformation64>() as u32,
            );
            map_nt_status(status)?;
        }

        // SetSystemFileCacheSize(-1, -1, 0) flush — link from kernel32.
        #[link(name = "kernel32")]
        extern "system" {
            fn SetSystemFileCacheSize(
                minimum_file_cache_size: usize,
                maximum_file_cache_size: usize,
                flags: u32,
            ) -> i32;
        }
        unsafe {
            let flush = usize::MAX; // (SIZE_T)-1
            if SetSystemFileCacheSize(flush, flush, 0) == 0 {
                return Err("failed");
            }
        }
        Ok(())
    }

    /// Writes each fixed volume's modified (dirty) file cache to disk with `FlushFileBuffers` on the
    /// volume handle. Windows requires a volume handle opened with `GENERIC_WRITE` (administrator)
    /// for this; a read-only handle is rejected with access denied. Removable, network, and optical
    /// drives are skipped. No undocumented FSCTL codes are sent.
    fn optimize_modified_file_cache() -> Result<(), &'static str> {
        use windows::Win32::Storage::FileSystem::GetDriveTypeW;
        const DRIVE_FIXED: u32 = 3;

        let volumes: Vec<char> = ('A'..='Z')
            .filter(|letter| {
                let root: Vec<u16> = format!("{letter}:\\").encode_utf16().chain(std::iter::once(0)).collect();
                unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_FIXED }
            })
            .collect();
        // One slow drive must not hold up the others.
        let results: Vec<FlushResult> = std::thread::scope(|scope| {
            let running: Vec<_> = volumes.iter().map(|letter| scope.spawn(move || flush_volume(*letter))).collect();
            running.into_iter().map(|flush| flush.join().unwrap_or(FlushResult::Failed)).collect()
        });
        let count = |wanted: FlushResult| results.iter().filter(|result| **result == wanted).count();
        let (tried, flushed, denied) = (results.len(), count(FlushResult::Flushed), count(FlushResult::Denied));
        if flushed > 0 {
            Ok(())
        } else if tried > 0 && denied == tried {
            Err("skippedNeedAdmin")
        } else {
            Err("failed")
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum FlushResult {
        Flushed,
        Denied,
        Failed,
    }

    fn flush_volume(letter: char) -> FlushResult {
        use windows::Win32::Foundation::{ERROR_ACCESS_DENIED, GENERIC_WRITE};
        let volume: Vec<u16> = format!("\\\\.\\{letter}:").encode_utf16().chain(std::iter::once(0)).collect();
        let failure = |code: WIN32_ERROR| {
            if code == ERROR_ACCESS_DENIED {
                FlushResult::Denied
            } else {
                FlushResult::Failed
            }
        };
        unsafe {
            let handle = match CreateFileW(
                PCWSTR(volume.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_NO_BUFFERING,
                None,
            ) {
                Ok(handle) if !handle.is_invalid() => handle,
                _ => return failure(GetLastError()),
            };
            let result = match FlushFileBuffers(handle) {
                Ok(()) => FlushResult::Flushed,
                Err(_) => failure(GetLastError()),
            };
            let _ = CloseHandle(handle);
            result
        }
    }

    fn trim_current_working_set() {
        use windows::Win32::System::Threading::SetProcessWorkingSetSize;
        unsafe {
            let process = GetCurrentProcess();
            let _ = SetProcessWorkingSetSize(process, usize::MAX, usize::MAX);
        }
    }

    fn enable_privilege(name: &str) -> bool {
        unsafe {
            let mut token = HANDLE::default();
            if OpenProcessToken(
                GetCurrentProcess(),
                TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY,
                &mut token,
            )
            .is_err()
            {
                return false;
            }

            let mut luid = windows::Win32::Foundation::LUID::default();
            let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
            if LookupPrivilegeValueW(PCWSTR::null(), PCWSTR(wide.as_ptr()), &mut luid).is_err() {
                let _ = CloseHandle(token);
                return false;
            }

            let mut tp = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES {
                    Luid: luid,
                    Attributes: SE_PRIVILEGE_ENABLED,
                }],
            };

            // AdjustTokenPrivileges can return success even when privileges were not assigned.
            SetLastError(WIN32_ERROR(0));
            if AdjustTokenPrivileges(token, false, Some(&mut tp), 0, None, None).is_err() {
                let _ = CloseHandle(token);
                return false;
            }
            let assigned = GetLastError() != ERROR_NOT_ALL_ASSIGNED;
            let _ = CloseHandle(token);
            assigned
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ordered_areas_follows_spec_order() {
        let selected = [
            MemoryArea::RegistryCache,
            MemoryArea::WorkingSet,
            MemoryArea::StandbyList,
        ];
        assert_eq!(
            ordered_areas(&selected),
            vec![
                MemoryArea::WorkingSet,
                MemoryArea::StandbyList,
                MemoryArea::RegistryCache,
            ]
        );
    }

    #[test]
    fn independent_areas_overlap_and_outcomes_keep_their_order() {
        use std::sync::Barrier;
        // Both sides wait for each other: this only finishes when they really run together.
        let together = Barrier::new(2);
        let steps = std::sync::Mutex::new(Vec::new());
        let ordered = ordered_areas(&[
            MemoryArea::ModifiedFileCache,
            MemoryArea::WorkingSet,
            MemoryArea::StandbyList,
            MemoryArea::CombinedPageList,
        ]);
        let mut progress = Vec::new();
        let outcomes = run_areas(
            &ordered,
            &|area| {
                if matches!(area, MemoryArea::ModifiedFileCache | MemoryArea::WorkingSet) {
                    together.wait();
                }
                if area != MemoryArea::ModifiedFileCache {
                    steps.lock().unwrap().push(area);
                }
                (AreaStatus::Ok, None)
            },
            &mut |step, total, area| progress.push((step, total, area)),
            &mut || false,
        );
        assert_eq!(outcomes.iter().map(|o| o.id).collect::<Vec<_>>(), ordered);
        assert_eq!(steps.into_inner().unwrap(), ordered[..3]);
        assert_eq!(progress.iter().map(|p| p.0).collect::<Vec<_>>(), [1, 2, 3, 4]);
        assert!(progress.iter().all(|p| p.1 == 4));
        assert_eq!(progress[3].2, MemoryArea::ModifiedFileCache);
    }

    #[test]
    fn cancelling_keeps_what_already_ran() {
        let ordered = ordered_areas(&[MemoryArea::WorkingSet, MemoryArea::StandbyList, MemoryArea::RegistryCache]);
        let run = |_: MemoryArea| (AreaStatus::Ok, None);
        let statuses = |outcomes: Vec<AreaOutcome>| {
            outcomes.into_iter().map(|o| (o.status, o.detail)).collect::<Vec<_>>()
        };
        let skipped = (AreaStatus::Skipped, Some("cancelled".to_string()));

        let mut asked = 0;
        let mut after_first = || {
            asked += 1;
            asked > 2
        };
        let outcomes = run_areas(&ordered, &run, &mut |_, _, _| {}, &mut after_first);
        assert_eq!(statuses(outcomes), [(AreaStatus::Ok, None), skipped.clone(), (AreaStatus::Ok, None)]);

        let outcomes = run_areas(&ordered, &run, &mut |_, _, _| {}, &mut || true);
        assert_eq!(statuses(outcomes), [skipped.clone(), skipped.clone(), skipped]);
    }

    #[cfg(windows)]
    #[test]
    fn memory_stats_follows_task_manager_semantics() {
        let stats = memory_stats().expect("memory stats are available on Windows");

        assert!(stats.physical_total > 0, "physical total must be positive");
        assert!(
            stats.physical_avail <= stats.physical_total,
            "available memory cannot exceed total"
        );
        assert_eq!(
            stats.physical_used,
            stats.physical_total.saturating_sub(stats.physical_avail),
            "used must be derived as total - available"
        );
        assert!(
            (0.0..=100.0).contains(&stats.physical_load_percent),
            "load percent must stay in 0..=100"
        );

        // Load must track used/total (Task Manager definition) instead of the
        // coarse kernel-reported dwMemoryLoad integer.
        let expected = stats.physical_used as f64 / stats.physical_total as f64 * 100.0;
        assert!(
            (stats.physical_load_percent as f64 - expected).abs() < 0.01,
            "load percent must equal used/total * 100"
        );

        // Virtual (commit) stats still come from GlobalMemoryStatusEx. Commit
        // total can legitimately be 0 on hosts without a paging file, so only
        // the computed load percentage is asserted here.
        assert!(
            (0.0..=100.0).contains(&stats.virtual_load_percent),
            "virtual load percent must stay in 0..=100"
        );
    }
}
