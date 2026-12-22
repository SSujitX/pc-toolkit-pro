//! Cleaner → Windows Disk Cleanup: runs the Windows cleanup handlers one after another, without
//! opening the Windows tool.
//!
//! "Everything" means every handler in [`AREAS`]: files Windows can recreate or no longer needs,
//! plus the Recycle Bin, which the confirm dialog names. `PreviousInstallations` is not one of
//! them, because deleting it takes away the way back to the earlier Windows version; Deep Cleanup
//! offers it as an item of its own. Handlers that can delete personal files are not even known to
//! the platform layer (see `pctoolkit_platform::VolumeCacheKind`).

use pctoolkit_platform::{empty_recycle_bin, VolumeCacheKind, VolumeCachePurgeStatus};
use serde::Serialize;

use crate::cleaner_deep::purge_on_worker;
use crate::history::code_label;
use crate::shared::{format_size, CoreResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Area {
    Handler(VolumeCacheKind),
    /// The same call as the page's own Recycle Bin action: every drive, current user.
    RecycleBin,
}

/// Quick ones first; `UpdateCleanup` can take minutes.
const AREAS: [Area; 21] = [
    Area::Handler(VolumeCacheKind::TemporaryFiles),
    Area::Handler(VolumeCacheKind::InternetCache),
    Area::Handler(VolumeCacheKind::ThumbnailCache),
    Area::Handler(VolumeCacheKind::ShaderCache),
    Area::Handler(VolumeCacheKind::DownloadedProgramFiles),
    Area::Handler(VolumeCacheKind::OfflineWebPages),
    Area::Handler(VolumeCacheKind::ErrorReports),
    Area::Handler(VolumeCacheKind::DefenderCache),
    Area::Handler(VolumeCacheKind::DeliveryOptimization),
    Area::RecycleBin,
    Area::Handler(VolumeCacheKind::DiagnosticData),
    Area::Handler(VolumeCacheKind::MemoryDumps),
    Area::Handler(VolumeCacheKind::Minidumps),
    Area::Handler(VolumeCacheKind::SetupLogs),
    Area::Handler(VolumeCacheKind::UpgradeLogs),
    Area::Handler(VolumeCacheKind::ActiveSetupTemp),
    Area::Handler(VolumeCacheKind::BranchCache),
    Area::Handler(VolumeCacheKind::ContentIndexer),
    Area::Handler(VolumeCacheKind::RetailDemo),
    Area::Handler(VolumeCacheKind::TemporarySetupFiles),
    Area::Handler(VolumeCacheKind::UpdateCleanup),
];

impl Area {
    fn code(self) -> &'static str {
        match self {
            Self::Handler(kind) => kind.code(),
            Self::RecycleBin => "recycleBin",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum DiskCleanupStatus {
    /// Clean now, or there was nothing to delete.
    Cleaned,
    /// Windows left files behind, usually because a program is using them.
    FilesLeft,
    NeedsAdmin,
    /// This Windows version does not have the handler, or it could not tell a size.
    NotAvailable,
    Failed,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskCleanupArea {
    /// Stable code, also used for progress.
    pub id: &'static str,
    pub status: DiskCleanupStatus,
    pub freed_bytes: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskCleanupReport {
    pub areas: Vec<DiskCleanupArea>,
    pub freed_bytes: u64,
    pub needs_admin_count: u32,
    /// Areas that still hold files: some were in use, or the handler failed.
    pub files_left_count: u32,
}

impl DiskCleanupReport {
    fn add(&mut self, area: DiskCleanupArea) {
        self.freed_bytes = self.freed_bytes.saturating_add(area.freed_bytes);
        match area.status {
            DiskCleanupStatus::NeedsAdmin => self.needs_admin_count += 1,
            DiskCleanupStatus::FilesLeft | DiskCleanupStatus::Failed => self.files_left_count += 1,
            DiskCleanupStatus::Cleaned | DiskCleanupStatus::NotAvailable => {}
        }
        self.areas.push(area);
    }

    /// Lines for Activity History: only areas where something happened or was held back.
    pub(crate) fn detail_lines(&self) -> Vec<String> {
        self.areas
            .iter()
            .filter_map(|area| {
                let name = code_label(area.id);
                let freed = format_size(area.freed_bytes);
                match area.status {
                    DiskCleanupStatus::Cleaned if area.freed_bytes > 0 => Some(format!("{name}: {freed}")),
                    DiskCleanupStatus::FilesLeft if area.freed_bytes > 0 => {
                        Some(format!("{name}: {freed}, some files are in use"))
                    }
                    DiskCleanupStatus::FilesLeft => Some(format!("{name}: files are in use")),
                    DiskCleanupStatus::NeedsAdmin => Some(format!("{name}: needs administrator rights")),
                    DiskCleanupStatus::Failed => Some(format!("{name}: Windows could not delete the files")),
                    DiskCleanupStatus::Cleaned | DiskCleanupStatus::NotAvailable => None,
                }
            })
            .collect()
    }
}

fn status_of(purge: VolumeCachePurgeStatus) -> DiskCleanupStatus {
    match purge {
        VolumeCachePurgeStatus::Completed | VolumeCachePurgeStatus::NothingToPurge => DiskCleanupStatus::Cleaned,
        VolumeCachePurgeStatus::Partial | VolumeCachePurgeStatus::Cancelled => DiskCleanupStatus::FilesLeft,
        VolumeCachePurgeStatus::NeedsAdmin => DiskCleanupStatus::NeedsAdmin,
        VolumeCachePurgeStatus::Unavailable => DiskCleanupStatus::NotAvailable,
        VolumeCachePurgeStatus::Failed => DiskCleanupStatus::Failed,
    }
}

fn clean_area(area: Area) -> DiskCleanupArea {
    let (status, freed_bytes) = match area {
        Area::Handler(kind) => match purge_on_worker(kind) {
            Some(purge) => (status_of(purge.status), purge.released_bytes),
            None => (DiskCleanupStatus::Failed, 0),
        },
        Area::RecycleBin => match empty_recycle_bin() {
            Ok(emptied) => (DiskCleanupStatus::Cleaned, emptied.released_bytes),
            Err(_) => (DiskCleanupStatus::Failed, 0),
        },
    };
    DiskCleanupArea { id: area.code(), status, freed_bytes }
}

/// Cleans every area. One that fails or is refused never stops the rest. `on_area` receives the
/// step number (from 1), the number of steps and the area code before each step.
///
/// Destructive: callers must have the user's confirmation.
pub(crate) fn run(
    on_area: impl FnMut(u64, u64, &'static str),
    check_cancel: impl Fn() -> CoreResult<()>,
) -> CoreResult<DiskCleanupReport> {
    run_with(clean_area, on_area, check_cancel)
}

fn run_with(
    clean: impl Fn(Area) -> DiskCleanupArea,
    mut on_area: impl FnMut(u64, u64, &'static str),
    check_cancel: impl Fn() -> CoreResult<()>,
) -> CoreResult<DiskCleanupReport> {
    let mut report = DiskCleanupReport::default();
    for (index, area) in AREAS.into_iter().enumerate() {
        check_cancel()?;
        on_area(index as u64 + 1, AREAS.len() as u64, area.code());
        report.add(clean(area));
    }
    // A cancel during the last step must not be reported as a finished run.
    check_cancel()?;
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::CoreError;
    use std::cell::Cell;

    fn result(area: Area, status: DiskCleanupStatus, freed_bytes: u64) -> DiskCleanupArea {
        DiskCleanupArea { id: area.code(), status, freed_bytes }
    }

    #[test]
    fn every_handler_runs_once_except_the_previous_windows_version() {
        for kind in VolumeCacheKind::ALL {
            let listed = AREAS.iter().filter(|area| **area == Area::Handler(kind)).count();
            let expected = usize::from(kind != VolumeCacheKind::PreviousInstallations);
            assert_eq!(listed, expected, "{kind:?}");
        }
        assert_eq!(AREAS.iter().filter(|area| **area == Area::RecycleBin).count(), 1);
    }

    #[test]
    fn one_failing_area_does_not_stop_the_rest_and_only_real_bytes_count() {
        let mut steps = Vec::new();
        let report = run_with(
            |area| match area {
                Area::Handler(VolumeCacheKind::TemporaryFiles) => result(area, DiskCleanupStatus::Failed, 0),
                Area::Handler(VolumeCacheKind::ErrorReports) => result(area, DiskCleanupStatus::FilesLeft, 1024),
                Area::Handler(VolumeCacheKind::UpdateCleanup) => result(area, DiskCleanupStatus::NeedsAdmin, 0),
                Area::Handler(VolumeCacheKind::BranchCache) => result(area, DiskCleanupStatus::NotAvailable, 0),
                Area::RecycleBin => result(area, DiskCleanupStatus::Cleaned, 2048),
                _ => result(area, DiskCleanupStatus::Cleaned, 0),
            },
            |current, total, code| steps.push((current, total, code)),
            || Ok(()),
        )
        .unwrap();
        assert_eq!(report.areas.len(), AREAS.len());
        assert_eq!((report.freed_bytes, report.needs_admin_count, report.files_left_count), (3072, 1, 2));
        assert_eq!(steps.first(), Some(&(1, 21, "temporaryFiles")));
        assert_eq!(steps.last(), Some(&(21, 21, "updateCleanup")));
        assert_eq!(
            report.detail_lines(),
            [
                "Temporary files: Windows could not delete the files",
                "Error reports: 1.0 KB, some files are in use",
                "Recycle bin: 2.0 KB",
                "Update cleanup: needs administrator rights",
            ]
        );
    }

    #[test]
    fn cancelling_stops_before_the_next_area() {
        let cleaned = Cell::new(0);
        let outcome = run_with(
            |area| {
                cleaned.set(cleaned.get() + 1);
                result(area, DiskCleanupStatus::Cleaned, 0)
            },
            |_, _, _| {},
            || if cleaned.get() == 3 { Err(CoreError::OperationCancelled) } else { Ok(()) },
        );
        assert!(matches!(outcome, Err(CoreError::OperationCancelled)));
        assert_eq!(cleaned.get(), 3);
    }

    #[test]
    fn purge_results_map_to_what_the_user_needs_to_know() {
        use VolumeCachePurgeStatus as P;
        assert_eq!(status_of(P::NothingToPurge), DiskCleanupStatus::Cleaned);
        assert_eq!(status_of(P::Partial), DiskCleanupStatus::FilesLeft);
        assert_eq!(status_of(P::NeedsAdmin), DiskCleanupStatus::NeedsAdmin);
        assert_eq!(status_of(P::Unavailable), DiskCleanupStatus::NotAvailable);
        assert_eq!(status_of(P::Failed), DiskCleanupStatus::Failed);
    }
}
