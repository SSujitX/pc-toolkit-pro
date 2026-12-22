use pctoolkit_platform::{
    empty_recycle_bin, is_user_admin, query_recycle_bin, MemoryOptimizeResult,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Mutex;

use crate::disk_cleanup::DiskCleanupReport;
use crate::history::{append_history, history_now_ms, HistoryOutcome, HistoryWrite};
use crate::shared::{CoreError, CoreResult};

pub(crate) static CANCELLED: AtomicBool = AtomicBool::new(false);
static BUSY: AtomicBool = AtomicBool::new(false);
/// Counts scans and cleanups. Background measurements stop when it changes, so nothing keeps
/// reading what the next operation is deleting.
static GENERATION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn operation_generation() -> u64 {
    GENERATION.load(Ordering::SeqCst)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CleanerCategory {
    TempFiles,
    RecycleBin,
    DiskCleanup,
    FreeMemory,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupScanItem {
    pub id: CleanerCategory,
    pub title_key: String,
    pub estimated_bytes: u64,
    pub requires_admin: bool,
    pub selected: bool,
    pub risk_key: String,
    pub detail_key: String,
    pub item_count: u32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupScan {
    pub items: Vec<CleanupScanItem>,
    pub is_admin: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupProgress {
    pub phase: String,
    pub current: u64,
    pub total: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupResult {
    pub freed_bytes: u64,
    pub files_removed: u64,
    pub log: Vec<String>,
    pub memory: Option<MemoryOptimizeResult>,
    /// Set when Windows Disk Cleanup ran.
    pub disk_cleanup: Option<DiskCleanupReport>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CleanupExecuteRequest {
    pub categories: Vec<CleanerCategory>,
    /// Product source for history: "cleaner" | "deepCleaner"
    #[serde(default = "default_cleanup_source")]
    pub source: String,
}

fn default_cleanup_source() -> String {
    "cleaner".into()
}

pub fn cancel_cleanup() {
    CANCELLED.store(true, Ordering::SeqCst);
}

pub(crate) fn check_cancel() -> CoreResult<()> {
    if CANCELLED.load(Ordering::SeqCst) {
        Err(CoreError::OperationCancelled)
    } else {
        Ok(())
    }
}

/// Holds the shared cleaner / Deep Cleanup busy flag; dropping it releases the flag, so
/// an early return or a panic (Care catches category panics) never leaves it stuck.
pub(crate) struct BusyGuard(());

impl Drop for BusyGuard {
    fn drop(&mut self) {
        BUSY.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn is_busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

pub(crate) fn acquire_busy() -> CoreResult<BusyGuard> {
    if BUSY
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return Err(CoreError::OperationBusy);
    }
    GENERATION.fetch_add(1, Ordering::SeqCst);
    CANCELLED.store(false, Ordering::SeqCst);
    Ok(BusyGuard(()))
}

pub fn scan_cleanup() -> CoreResult<CleanupScan> {
    scan_cleanup_with_progress(|_| {})
}

pub fn scan_cleanup_with_progress<F>(mut on_progress: F) -> CoreResult<CleanupScan>
where
    F: FnMut(CleanupProgress),
{
    let _busy = acquire_busy()?;
    let result = (|| {
        // Scan is read-only and does not require elevation.
        let is_admin = is_user_admin();
        on_progress(CleanupProgress {
            phase: "scanning".into(),
            current: 0,
            total: 4,
            message: "Temp & Prefetch".into(),
        });
        check_cancel()?;
        let (temp_bytes, temp_count) = estimate_temp_bytes(&mut on_progress)?;
        check_cancel()?;
        let recycle = query_recycle_bin().unwrap_or_default();
        on_progress(CleanupProgress {
            phase: "scanning".into(),
            current: 4,
            total: 4,
            message: "Complete".into(),
        });
        Ok(CleanupScan {
            is_admin,
            items: vec![
                CleanupScanItem {
                    id: CleanerCategory::TempFiles,
                    title_key: "deepCleaner.tempFiles".into(),
                    estimated_bytes: temp_bytes,
                    requires_admin: false,
                    selected: true,
                    risk_key: "deepCleaner.riskLow".into(),
                    detail_key: "deepCleaner.tempFilesDetail".into(),
                    item_count: temp_count.max(1),
                },
                CleanupScanItem {
                    id: CleanerCategory::RecycleBin,
                    title_key: "deepCleaner.recycleBin".into(),
                    estimated_bytes: recycle.bytes,
                    requires_admin: false,
                    selected: true,
                    risk_key: "deepCleaner.riskLow".into(),
                    detail_key: "deepCleaner.recycleBinDetail".into(),
                    item_count: recycle.item_count.max(1) as u32,
                },
                CleanupScanItem {
                    id: CleanerCategory::DiskCleanup,
                    title_key: "deepCleaner.diskCleanup".into(),
                    estimated_bytes: 0,
                    requires_admin: false,
                    selected: false,
                    risk_key: "deepCleaner.riskMedium".into(),
                    detail_key: "deepCleaner.diskCleanupDetail".into(),
                    item_count: 1,
                },
                CleanupScanItem {
                    id: CleanerCategory::FreeMemory,
                    title_key: "deepCleaner.freeMemory".into(),
                    estimated_bytes: 0,
                    requires_admin: false,
                    selected: false,
                    risk_key: "deepCleaner.riskLow".into(),
                    detail_key: "deepCleaner.freeMemoryDetail".into(),
                    item_count: 1,
                },
            ],
        })
    })();
    result
}

pub fn execute_cleanup<F>(
    request: CleanupExecuteRequest,
    mut on_progress: F,
) -> CoreResult<CleanupResult>
where
    F: FnMut(CleanupProgress),
{
    let _busy = acquire_busy()?;
    let started_at_ms = history_now_ms();
    let mut source = "cleaner";
    let mut title_key = "history.titles.cleaner".to_string();
    if request.source == "deepCleaner" {
        source = "deepCleaner";
        title_key = "history.titles.deepCleaner".into();
    } else if request.source == "memoryCleaner" {
        source = "memoryCleaner";
        title_key = "history.titles.memoryCleaner".into();
    }
    let selected_count = request.categories.len() as u32;
    let result = (|| {
        let mut freed_bytes = 0u64;
        let mut files_removed = 0u64;
        let mut log = Vec::new();
        let mut memory = None;
        let mut disk_cleanup = None;
        let total = request.categories.len() as u64;

        for (index, category) in request.categories.iter().enumerate() {
            check_cancel()?;
            on_progress(CleanupProgress {
                phase: "executing".into(),
                current: index as u64 + 1,
                total,
                message: format!("{category:?}"),
            });

            match category {
                CleanerCategory::TempFiles => {
                    // User-writable temp only by default — no admin gate.
                    let (bytes, count, lines) = clean_temp_paths()?;
                    freed_bytes += bytes;
                    files_removed += count;
                    log.extend(lines);
                }
                CleanerCategory::RecycleBin => {
                    let emptied = empty_recycle_bin()?;
                    freed_bytes += emptied.released_bytes;
                    files_removed += emptied.released_items;
                    log.push("Recycle bin emptied".into());
                }
                CleanerCategory::DiskCleanup => {
                    let report = crate::disk_cleanup::run(
                        |current, total, area| {
                            on_progress(CleanupProgress {
                                phase: "executing".into(),
                                current,
                                total,
                                message: area.into(),
                            });
                        },
                        check_cancel,
                    )?;
                    freed_bytes += report.freed_bytes;
                    log.extend(report.detail_lines());
                    disk_cleanup = Some(report);
                }
                CleanerCategory::FreeMemory => {
                    let mem = crate::memory::optimize_from_cleaner_category(
                        |current, total, area| {
                            on_progress(CleanupProgress {
                                phase: "executing".into(),
                                current: current as u64,
                                total: total as u64,
                                message: area.as_str().into(),
                            });
                        },
                        || CANCELLED.load(Ordering::SeqCst),
                    )?;
                    freed_bytes += mem.freed_bytes;
                    for line in mem.areas.iter().map(|o| {
                        format!(
                            "{}: {:?}",
                            o.id.as_str(),
                            o.status
                        )
                    }) {
                        log.push(line);
                    }
                    log.push(format!(
                        "Memory optimized: freed {} (measured)",
                        crate::shared::format_size(mem.freed_bytes)
                    ));
                    memory = Some(mem);
                }
            }
        }

        let result = CleanupResult {
            freed_bytes,
            files_removed,
            log,
            memory,
            disk_cleanup,
        };
        let finished_at_ms = history_now_ms();
        append_history(HistoryWrite {
            category: source.into(),
            title_key: title_key.clone(),
            summary: cleanup_summary(&request.categories, &result),
            started_at_ms,
            finished_at_ms,
            outcome: cleanup_outcome(&result),
            planned_bytes: None,
            result_bytes: Some(result.freed_bytes),
            selected_item_count: selected_count,
            affected_item_count: result.files_removed as u32,
            failed_item_count: result
                .disk_cleanup
                .as_ref()
                .map_or(0, |report| report.needs_admin_count),
            detail_lines: result.log.clone(),
            action: "execute_cleanup".into(),
            detail: Some(format!("freed={}", result.freed_bytes)),
        });
        Ok(result)
    })();
    if let Err(CoreError::OperationCancelled) = &result {
        append_history(HistoryWrite {
            category: source.into(),
            title_key,
            summary: "Cancelled by user".into(),
            started_at_ms,
            finished_at_ms: history_now_ms(),
            outcome: HistoryOutcome::Cancelled,
            planned_bytes: None,
            result_bytes: None,
            selected_item_count: selected_count,
            affected_item_count: 0,
            failed_item_count: 0,
            detail_lines: vec!["Cleanup cancelled before completion.".into()],
            action: "execute_cleanup".into(),
            detail: Some("cancelled".into()),
        });
    }
    result
}

/// Refused areas make the run "partly done". Files a program is using do not: skipping them is
/// normal for every cleanup, and the details name them.
fn cleanup_outcome(result: &CleanupResult) -> HistoryOutcome {
    match &result.disk_cleanup {
        Some(report) if report.needs_admin_count > 0 => HistoryOutcome::CompletedWithWarnings,
        _ => HistoryOutcome::Completed,
    }
}

/// One line for Activity History, in the words of what was done.
fn cleanup_summary(categories: &[CleanerCategory], result: &CleanupResult) -> String {
    if result.disk_cleanup.is_some() && categories.len() == 1 {
        return "Ran Windows Disk Cleanup".into();
    }
    if categories.iter().all(|c| matches!(c, CleanerCategory::FreeMemory)) {
        return "Cleaned memory".into();
    }
    match result.files_removed {
        1 => "Removed 1 item".into(),
        n => format!("Removed {n} items"),
    }
}

/// User temp roots — always readable without elevation.
fn user_temp_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Ok(p) = std::env::var("TEMP") {
        roots.push(PathBuf::from(p));
    }
    if let Ok(p) = std::env::var("TMP") {
        roots.push(PathBuf::from(p));
    }
    if let Ok(profile) = std::env::var("USERPROFILE") {
        roots.push(PathBuf::from(profile).join("AppData\\Local\\Temp"));
    }
    // Deduplicate
    roots.sort();
    roots.dedup();
    roots
}

/// System paths — best-effort only; skip silently if Access Denied.
fn system_temp_roots() -> Vec<PathBuf> {
    vec![
        PathBuf::from(r"C:\Windows\Temp"),
        PathBuf::from(r"C:\Windows\Prefetch"),
    ]
}

fn estimate_temp_bytes<F>(on_progress: &mut F) -> CoreResult<(u64, u32)>
where
    F: FnMut(CleanupProgress),
{
    let mut total = 0u64;
    let mut count = 0u32;
    let roots: Vec<PathBuf> = user_temp_roots().into_iter().chain(system_temp_roots()).collect();
    let total_roots = roots.len().max(1) as u64;
    for (index, root) in roots.into_iter().enumerate() {
        check_cancel()?;
        on_progress(CleanupProgress {
            phase: "scanning".into(),
            current: index as u64 + 1,
            total: total_roots,
            message: root.display().to_string(),
        });
        let (bytes, entries) = dir_size_capped(&root, 8000);
        total += bytes;
        count += entries;
    }
    Ok((total, count))
}

fn dir_size_capped(path: &Path, max_entries: usize) -> (u64, u32) {
    let mut total = 0u64;
    let mut count = 0u32;
    let walker = walkdir_shallow(path);
    for entry in walker {
        if CANCELLED.load(Ordering::Relaxed) {
            break;
        }
        if count as usize >= max_entries {
            break;
        }
        count += 1;
        if let Ok(meta) = entry.metadata() {
            if meta.is_file() {
                total += meta.len();
            }
        }
    }
    (total, count)
}

fn walkdir_shallow(path: &Path) -> Vec<std::fs::DirEntry> {
    let mut out = Vec::new();
    // Permission denied → empty (skip and continue)
    let Ok(read) = fs::read_dir(path) else {
        return out;
    };
    for entry in read.flatten() {
        out.push(entry);
        if out.len() > 2000 {
            break;
        }
    }
    out
}

fn clean_temp_paths() -> CoreResult<(u64, u64, Vec<String>)> {
    let mut freed = 0u64;
    let mut files = 0u64;
    let mut log = Vec::new();
    // Prefer user temp; system temp is best-effort without aborting on ACL errors.
    for root in user_temp_roots().into_iter().chain(system_temp_roots()) {
        check_cancel()?;
        let (b, c) = clean_dir_contents(&root);
        freed += b;
        files += c;
        if c > 0 || root_readable(&root) {
            log.push(format!("Cleaned {} ({} files)", root.display(), c));
        } else {
            log.push(format!("Skipped {} (not accessible)", root.display()));
        }
    }
    Ok((freed, files, log))
}

fn root_readable(path: &Path) -> bool {
    fs::read_dir(path).is_ok()
}

fn clean_dir_contents(path: &Path) -> (u64, u64) {
    let mut freed = 0u64;
    let mut files = 0u64;
    let Ok(read) = fs::read_dir(path) else {
        return (0, 0);
    };
    for entry in read.flatten() {
        if CANCELLED.load(Ordering::SeqCst) {
            break;
        }
        let p = entry.path();
        if p.is_file() {
            if let Ok(meta) = fs::metadata(&p) {
                let len = meta.len();
                if fs::remove_file(&p).is_ok() {
                    freed += len;
                    files += 1;
                }
            }
        } else if p.is_dir() {
            if let Ok(meta) = dir_tree_size(&p) {
                if fs::remove_dir_all(&p).is_ok() {
                    freed += meta;
                    files += 1;
                }
            }
        }
    }
    (freed, files)
}

fn dir_tree_size(path: &Path) -> std::io::Result<u64> {
    let mut total = 0u64;
    for entry in fs::read_dir(path)? {
        let entry = entry?;
        let meta = entry.metadata()?;
        if meta.is_file() {
            total += meta.len();
        } else if meta.is_dir() {
            total += dir_tree_size(&entry.path()).unwrap_or(0);
        }
    }
    Ok(total)
}

#[allow(dead_code)]
static _UNUSED: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    fn result(disk_cleanup: Option<DiskCleanupReport>) -> CleanupResult {
        CleanupResult { freed_bytes: 0, files_removed: 3, log: Vec::new(), memory: None, disk_cleanup }
    }

    #[test]
    fn a_disk_cleanup_run_is_named_and_partly_done_only_without_rights() {
        let ran = |needs_admin_count, files_left_count| {
            result(Some(DiskCleanupReport { needs_admin_count, files_left_count, ..Default::default() }))
        };
        assert_eq!(cleanup_summary(&[CleanerCategory::DiskCleanup], &ran(0, 0)), "Ran Windows Disk Cleanup");
        assert_eq!(cleanup_summary(&[CleanerCategory::TempFiles], &result(None)), "Removed 3 items");
        assert!(matches!(cleanup_outcome(&ran(0, 2)), HistoryOutcome::Completed));
        assert!(matches!(cleanup_outcome(&ran(4, 0)), HistoryOutcome::CompletedWithWarnings));
        assert!(matches!(cleanup_outcome(&result(None)), HistoryOutcome::Completed));
    }
}
