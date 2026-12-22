//! Care scan / fix orchestration.
//!
//! - Scans run the selected categories in parallel on a small pool.
//!   Execution order is longest-expected-first so one slow category does not finish last on an
//!   otherwise idle pool; display order is always [`CareCategoryId::ALL`].
//! - Overall percent is weighted by each category's expected duration, learned per category as an
//!   exponential moving average persisted in `%LOCALAPPDATA%\PC Toolkit Pro\care-timings.json`
//!   (unreadable / missing → `default_weight_ms`). Running categories interpolate by elapsed /
//!   expected, capped at 95 %, so the bar never stalls on one slow category.
//! - A check that can finish later (`CareCategory::can_finish_later`: a winget download, the
//!   Windows Update search) has a thread of its own and never holds the others back: the scan
//!   returns with that check in state `checking`, and its result follows as a [`CareLateResult`].
//!   A new scan ends the late checks of the one before it.
//! - Progress events are full snapshots, throttled to ~50 ms; state transitions emit at once.
//! - The last scan stays in Core. Fix requests carry category + item ids only; ids that are not in
//!   the last scan are skipped (`unknownItem`). Auto fix = `Safe && fixable && (!needs_admin || admin)`.
//! - History gets one record per scan (once its last check is done) and per fix with counts only (no paths, no item names).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};

use super::categories;
use super::{
    CareCategory, CareCategoryId, CareCategoryScan, CareCategoryState, CareContext, CareEvent, CareFixResult,
    CareFixStatus, CareItem, CareRisk,
};
use crate::history::{append_history, code_label, history_now_ms, outcome_counts, HistoryOutcome, HistoryWrite};
use crate::power::{execute_power, PowerAction};
use crate::shared::{CoreError, CoreResult};

/// Minimum spacing between non-forced progress events.
pub const EVENT_INTERVAL: Duration = Duration::from_millis(50);
/// Running categories never report more than this fraction of their weight.
const RUNNING_CAP: f64 = 0.95;
/// EMA smoothing for learned timings (weight of the newest sample).
const TIMING_ALPHA: f64 = 0.3;
/// The checks mostly wait for the drive, for other processes or for the network, so there are more
/// of them at once than a small processor has cores.
const WORKERS: usize = 6;
const TIMINGS_VERSION: u32 = 1;

// ---------------------------------------------------------------------------------------------
// Protocol
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CarePhase {
    Scanning,
    Fixing,
    Complete,
}

/// Per-category lifecycle inside one operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum CareRunStatus {
    Queued,
    Running,
    Done,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CareCategoryProgress {
    pub category: CareCategoryId,
    pub status: CareRunStatus,
    /// Final scan state once `status == done` (fix phase: Clean / Issues summarizing the fix).
    pub state: Option<CareCategoryState>,
    /// Issues found so far (scan) or items fixed so far (fix).
    pub count: u64,
    pub elapsed_ms: u64,
}

/// Full progress snapshot (cheap: at most 11 rows).
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CareProgress {
    pub phase: CarePhase,
    /// Weighted overall percent, 0..=100.
    pub percent: f64,
    /// Selected categories in display order.
    pub categories: Vec<CareCategoryProgress>,
    /// Category whose `current_text` is shown.
    pub current_category: Option<CareCategoryId>,
    /// Display-only path / item text. Never logged or persisted.
    pub current_text: String,
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CareScanReport {
    pub scan_id: String,
    /// Selected categories in display order.
    pub categories: Vec<CareCategoryScan>,
    pub is_admin: bool,
    /// The user pressed Stop; unfinished categories are `skipped`.
    pub stopped: bool,
    pub started_at_ms: i64,
    pub elapsed_ms: u64,
}

/// Result of a check that was still running when its scan returned.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CareLateResult {
    pub scan_id: String,
    pub result: CareCategoryScan,
    /// Time since the start of the scan.
    pub elapsed_ms: u64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CareFixSelection {
    pub category: CareCategoryId,
    pub item_ids: Vec<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum CareAfterAction {
    #[default]
    None,
    Shutdown,
    Restart,
    Sleep,
    Hibernate,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct CareFixRequest {
    /// Explicit picks (ignored when `auto`).
    #[serde(default)]
    pub items: Vec<CareFixSelection>,
    /// Fix every auto-fixable item of the last scan.
    #[serde(default)]
    pub auto: bool,
    #[serde(default)]
    pub after_action: CareAfterAction,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CareFixReport {
    pub results: Vec<CareFixResult>,
    pub fixed: u64,
    pub partial: u64,
    pub failed: u64,
    pub skipped: u64,
    pub freed_bytes: u64,
    pub undoable: u64,
    pub stopped: bool,
    pub elapsed_ms: u64,
    pub after_action: CareAfterAction,
    /// Typed failure of the after-action (`failed`), if it was attempted and failed.
    pub after_action_error: Option<String>,
    /// Seconds until a scheduled shutdown / restart (cancellable via `cancel_care_after_action`).
    pub after_action_delay_secs: Option<u64>,
}

/// Grace period before an Auto fix shutdown / restart so the user can save work or cancel.
pub const CARE_AFTER_ACTION_DELAY_SECS: u64 = 60;

/// Cancel a pending Auto fix shutdown / restart.
pub fn cancel_care_after_action() -> CoreResult<()> {
    pctoolkit_platform::cancel_scheduled_shutdown().map_err(Into::into)
}

// ---------------------------------------------------------------------------------------------
// Global operation state
// ---------------------------------------------------------------------------------------------

static BUSY: AtomicBool = AtomicBool::new(false);
static STOP: OnceLock<Arc<AtomicBool>> = OnceLock::new();
static SKIPS: Mutex<Option<HashMap<CareCategoryId, Arc<AtomicBool>>>> = Mutex::new(None);
static LAST_SCAN: Mutex<Option<CareScanReport>> = Mutex::new(None);
/// Stop flag of the late checks of the newest scan.
static LATE_STOP: Mutex<Option<Arc<AtomicBool>>> = Mutex::new(None);
static REGISTRY: OnceLock<Vec<Box<dyn CareCategory>>> = OnceLock::new();

fn stop_flag() -> Arc<AtomicBool> {
    STOP.get_or_init(|| Arc::new(AtomicBool::new(false))).clone()
}

fn registry() -> &'static [Box<dyn CareCategory>] {
    REGISTRY.get_or_init(categories::all)
}

pub(crate) fn is_busy() -> bool {
    BUSY.load(Ordering::SeqCst)
}

struct BusyGuard;

impl BusyGuard {
    fn acquire() -> CoreResult<Self> {
        if BUSY.compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst).is_err() {
            return Err(CoreError::OperationBusy);
        }
        stop_flag().store(false, Ordering::SeqCst);
        Ok(Self)
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        *SKIPS.lock().unwrap_or_else(|e| e.into_inner()) = None;
        BUSY.store(false, Ordering::SeqCst);
    }
}

fn install_skips(flags: &HashMap<CareCategoryId, Arc<AtomicBool>>) {
    *SKIPS.lock().unwrap_or_else(|e| e.into_inner()) = Some(flags.clone());
}

/// Stop the running scan or fix. Categories not reached are reported `skipped`.
pub fn stop_care() {
    stop_flag().store(true, Ordering::SeqCst);
}

/// Skip one category of the running scan / fix (queued or running). No-op when idle.
pub fn skip_care_category(category: CareCategoryId) {
    if let Some(map) = SKIPS.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        if let Some(flag) = map.get(&category) {
            flag.store(true, Ordering::SeqCst);
        }
    }
}

/// End the late checks of the previous scan and return the flag for those of the next one.
fn renew_late_stop() -> Arc<AtomicBool> {
    let next = Arc::new(AtomicBool::new(false));
    if let Some(previous) = LATE_STOP.lock().unwrap_or_else(|e| e.into_inner()).replace(next.clone()) {
        previous.store(true, Ordering::SeqCst);
    }
    next
}

/// The last completed scan held in Core (for re-opening the results view).
pub fn last_care_scan() -> Option<CareScanReport> {
    LAST_SCAN.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

// ---------------------------------------------------------------------------------------------
// Pure helpers (unit tested)
// ---------------------------------------------------------------------------------------------

/// Overall percent from per-category weights and fractions (0..=1, already capped for running).
pub fn weighted_percent(parts: &[(f64, f64)]) -> f64 {
    let total: f64 = parts.iter().map(|(w, _)| w.max(1.0)).sum();
    if total <= 0.0 {
        return 0.0;
    }
    let done: f64 = parts.iter().map(|(w, f)| w.max(1.0) * f.clamp(0.0, 1.0)).sum();
    (done / total * 100.0).clamp(0.0, 100.0)
}

/// Fraction of a running category: elapsed / expected, capped at [`RUNNING_CAP`].
pub fn running_fraction(elapsed_ms: u64, expected_ms: f64) -> f64 {
    if expected_ms <= 0.0 {
        return RUNNING_CAP;
    }
    (elapsed_ms as f64 / expected_ms).min(RUNNING_CAP)
}

/// New moving average from the previous value (if any) and a fresh sample.
pub fn ema(previous: Option<f64>, sample_ms: f64) -> f64 {
    match previous {
        Some(prev) if prev.is_finite() && prev > 0.0 => prev + TIMING_ALPHA * (sample_ms - prev),
        _ => sample_ms,
    }
}

/// Event throttle: non-forced events pass at most once per interval.
#[derive(Debug)]
pub struct Throttle {
    interval: Duration,
    last: Option<Instant>,
}

impl Throttle {
    pub fn new(interval: Duration) -> Self {
        Self { interval, last: None }
    }

    pub fn ready(&mut self, now: Instant, force: bool) -> bool {
        let due = force || self.last.is_none_or(|t| now.saturating_duration_since(t) >= self.interval);
        if due {
            self.last = Some(now);
        }
        due
    }
}

/// Items Auto fix may touch.
pub fn auto_fixable(item: &CareItem, is_admin: bool) -> bool {
    item.risk == CareRisk::Safe && item.fixable && (!item.needs_admin || is_admin)
}

/// Badge count of one category: the rows the user can act on (all rows when none is fixable).
/// Never the files behind a row: 5,000 temporary files are one thing to clean, not 5,000 issues.
pub fn issue_count(scan: &CareCategoryScan) -> u64 {
    let fixable = scan.items.iter().filter(|i| i.fixable).count() as u64;
    if fixable > 0 {
        fixable
    } else {
        scan.items.len() as u64
    }
}

/// Planned fix work: ids per category (display order) plus results for ids rejected up front.
#[derive(Debug, Default)]
pub struct FixPlan {
    pub work: Vec<(CareCategoryId, Vec<String>)>,
    pub rejected: Vec<CareFixResult>,
}

fn rejected(category: CareCategoryId, id: &str, reason: &str) -> CareFixResult {
    CareFixResult {
        item_id: id.to_string(),
        category,
        status: CareFixStatus::Skipped,
        reason: Some(reason.to_string()),
        freed_bytes: 0,
        undoable: false,
    }
}

/// Route a fix request against the last scan. Never trusts anything but ids.
pub fn plan_fix(scan: &CareScanReport, request: &CareFixRequest, is_admin: bool) -> FixPlan {
    let mut plan = FixPlan::default();
    let by_category: HashMap<CareCategoryId, &CareCategoryScan> =
        scan.categories.iter().map(|c| (c.category, c)).collect();
    let mut wanted: BTreeMap<usize, (CareCategoryId, Vec<String>)> = BTreeMap::new();

    if request.auto {
        for cat in &scan.categories {
            let ids: Vec<String> = cat
                .items
                .iter()
                .filter(|i| auto_fixable(i, is_admin))
                .map(|i| i.id.clone())
                .collect();
            if !ids.is_empty() {
                wanted.insert(display_position(cat.category), (cat.category, ids));
            }
        }
    } else {
        for selection in &request.items {
            let Some(cat) = by_category.get(&selection.category) else {
                plan.rejected
                    .extend(selection.item_ids.iter().map(|id| rejected(selection.category, id, "unknownItem")));
                continue;
            };
            let items: HashMap<&str, &CareItem> = cat.items.iter().map(|i| (i.id.as_str(), i)).collect();
            let mut seen = HashSet::new();
            for id in &selection.item_ids {
                if !seen.insert(id.as_str()) {
                    continue;
                }
                match items.get(id.as_str()) {
                    None => plan.rejected.push(rejected(selection.category, id, "unknownItem")),
                    Some(item) if !item.fixable => plan.rejected.push(rejected(selection.category, id, "notFixable")),
                    Some(item) if item.needs_admin && !is_admin => {
                        plan.rejected.push(rejected(selection.category, id, "needsAdmin"))
                    }
                    Some(_) => wanted
                        .entry(display_position(selection.category))
                        .or_insert_with(|| (selection.category, Vec::new()))
                        .1
                        .push(id.clone()),
                }
            }
        }
    }
    plan.work = wanted.into_values().collect();
    plan
}

/// Make sure every requested id has exactly one result (category bugs must not lose items).
fn normalize_results(category: CareCategoryId, ids: &[String], results: Vec<CareFixResult>) -> Vec<CareFixResult> {
    let mut by_id: HashMap<String, CareFixResult> = HashMap::new();
    for mut r in results {
        if ids.contains(&r.item_id) {
            r.category = category;
            by_id.entry(r.item_id.clone()).or_insert(r);
        }
    }
    ids.iter()
        .map(|id| by_id.remove(id).unwrap_or_else(|| rejected(category, id, "noResult")))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Timings persistence
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct TimingsFile {
    version: u32,
    /// Category id → expected scan duration (ms).
    categories: BTreeMap<String, f64>,
}

fn timings_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("PC Toolkit Pro").join("care-timings.json"))
}

/// Read policy: missing / unreadable / other version → empty (defaults apply).
fn load_timings() -> BTreeMap<String, f64> {
    timings_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<TimingsFile>(&raw).ok())
        .filter(|t| t.version == TIMINGS_VERSION)
        .map(|t| t.categories.into_iter().filter(|(_, v)| v.is_finite() && *v > 0.0).collect())
        .unwrap_or_default()
}

fn save_timings(categories: BTreeMap<String, f64>) {
    let Some(path) = timings_path() else { return };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let file = TimingsFile { version: TIMINGS_VERSION, categories };
    if let Ok(raw) = serde_json::to_string_pretty(&file) {
        let _ = fs::write(path, raw);
    }
}

/// Learn only from checks that ran to a real conclusion.
fn learn_timings(scans: &[CareCategoryScan]) {
    static LOCK: Mutex<()> = Mutex::new(());
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut timings = load_timings();
    for scan in scans {
        if matches!(scan.state, CareCategoryState::Skipped | CareCategoryState::Failed | CareCategoryState::Checking) {
            continue;
        }
        let key = scan.category.as_str().to_string();
        let next = ema(timings.get(&key).copied(), scan.elapsed_ms.max(1) as f64);
        timings.insert(key, next);
    }
    save_timings(timings);
}

// ---------------------------------------------------------------------------------------------
// Scan
// ---------------------------------------------------------------------------------------------

enum Msg {
    Started(usize),
    Event(CareEvent),
    Done(usize, CareCategoryScan),
}

struct Row {
    category: CareCategoryId,
    weight: f64,
    /// Not waited for, so it has no share in the percent.
    late: bool,
    status: CareRunStatus,
    state: Option<CareCategoryState>,
    count: u64,
    started: Option<Instant>,
    elapsed_ms: u64,
}

fn snapshot(phase: CarePhase, rows: &[Row], current: &Option<(CareCategoryId, String)>, started: Instant) -> CareProgress {
    let now = Instant::now();
    let parts: Vec<(f64, f64)> = rows
        .iter()
        .filter(|r| !r.late)
        .map(|r| {
            let fraction = match r.status {
                CareRunStatus::Queued => 0.0,
                CareRunStatus::Done => 1.0,
                CareRunStatus::Running => {
                    let elapsed = r.started.map(|s| now.duration_since(s).as_millis() as u64).unwrap_or(0);
                    running_fraction(elapsed, r.weight)
                }
            };
            (r.weight, fraction)
        })
        .collect();
    CareProgress {
        phase,
        percent: if phase == CarePhase::Complete { 100.0 } else { weighted_percent(&parts) },
        categories: rows
            .iter()
            .map(|r| CareCategoryProgress {
                category: r.category,
                status: r.status,
                state: r.state,
                count: r.count,
                elapsed_ms: match (r.status, r.started) {
                    (CareRunStatus::Running, Some(s)) => now.duration_since(s).as_millis() as u64,
                    _ => r.elapsed_ms,
                },
            })
            .collect(),
        current_category: current.as_ref().map(|(c, _)| *c),
        current_text: current.as_ref().map(|(_, t)| t.clone()).unwrap_or_default(),
        elapsed_ms: started.elapsed().as_millis() as u64,
    }
}

/// Run one category's scan, converting panics and errors into honest states.
fn scan_one(category: &dyn CareCategory, ctx: &CareContext) -> CareCategoryScan {
    let id = category.id();
    let started = Instant::now();
    let outcome = catch_unwind(AssertUnwindSafe(|| category.scan(ctx)));
    let mut scan = match outcome {
        Ok(Ok(scan)) => scan,
        Ok(Err(CoreError::OperationCancelled)) => super::skipped(id),
        Ok(Err(CoreError::OperationBusy)) => {
            CareCategoryScan::with_state(id, CareCategoryState::Skipped, Some("busy"))
        }
        Ok(Err(CoreError::PermissionDenied)) => {
            CareCategoryScan::with_state(id, CareCategoryState::Failed, Some("needsAdmin"))
        }
        Ok(Err(_)) => CareCategoryScan::with_state(id, CareCategoryState::Failed, Some("failed")),
        Err(_) => CareCategoryScan::with_state(id, CareCategoryState::Failed, Some("panicked")),
    };
    // A category that was skipped / stopped mid-way may return partial items; never present
    // partial results as a finished scan.
    if ctx.should_stop() && scan.state != CareCategoryState::Skipped {
        scan = super::skipped(id);
    }
    scan.category = id;
    scan.elapsed_ms = started.elapsed().as_millis() as u64;
    scan
}

fn event_sink(tx: mpsc::Sender<Msg>) -> Arc<dyn Fn(CareEvent) + Send + Sync> {
    let tx = Mutex::new(tx);
    Arc::new(move |event| {
        let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(Msg::Event(event));
    })
}

/// The checks of a scan that nobody waits for, and the flag that ends them.
pub(crate) struct LateChecks<'a> {
    pub categories: &'a [&'static dyn CareCategory],
    pub stop: Arc<AtomicBool>,
}

/// Late checks that were still running when their scan returned.
pub(crate) struct PendingChecks {
    left: usize,
    results: mpsc::Receiver<Msg>,
}

impl Iterator for PendingChecks {
    type Item = CareCategoryScan;

    /// Waits for the next result.
    fn next(&mut self) -> Option<CareCategoryScan> {
        while self.left > 0 {
            if let Msg::Done(_, scan) = self.results.recv().ok()? {
                self.left -= 1;
                return Some(scan);
            }
        }
        None
    }
}

fn start_late_check(
    index: usize,
    category: &'static dyn CareCategory,
    is_admin: bool,
    stop: Arc<AtomicBool>,
    skip: Arc<AtomicBool>,
    tx: &mpsc::Sender<Msg>,
) {
    let thread_tx = tx.clone();
    let started = std::thread::Builder::new().name("care-late-check".into()).spawn(move || {
        let _ = thread_tx.send(Msg::Started(index));
        let ctx = CareContext::new(is_admin, stop, skip, event_sink(thread_tx.clone()));
        let _ = thread_tx.send(Msg::Done(index, scan_one(category, &ctx)));
    });
    if started.is_err() {
        let failed = CareCategoryScan::with_state(category.id(), CareCategoryState::Failed, Some("failed"));
        let _ = tx.send(Msg::Done(index, failed));
    }
}

/// Engine core with injectable categories (tests use fakes). Waits for `categories` only; late
/// checks that are not done by then are `checking` in the report and come out of the returned
/// [`PendingChecks`]. The caller owns busy state, history, and persistence.
pub(crate) fn run_scan<E>(
    categories: &[&dyn CareCategory],
    late: LateChecks<'_>,
    weights: &HashMap<CareCategoryId, f64>,
    is_admin: bool,
    stop: Arc<AtomicBool>,
    skips: &HashMap<CareCategoryId, Arc<AtomicBool>>,
    workers: usize,
    on_event: E,
) -> (CareScanReport, Option<PendingChecks>)
where
    E: Fn(CareProgress) + Send + Sync,
{
    let started = Instant::now();
    let started_at_ms = history_now_ms();
    let skip_flag = |id: CareCategoryId| skips.get(&id).cloned().unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
    // Rows and results: `categories` first, then the late checks.
    let count = categories.len() + late.categories.len();
    let mut rows: Vec<Row> = categories
        .iter()
        .copied()
        .chain(late.categories.iter().map(|c| *c as &dyn CareCategory))
        .enumerate()
        .map(|(i, c)| Row {
            category: c.id(),
            late: i >= categories.len(),
            weight: weights
                .get(&c.id())
                .copied()
                .unwrap_or_else(|| c.default_weight_ms() as f64)
                .max(1.0),
            status: CareRunStatus::Queued,
            state: None,
            count: 0,
            started: None,
            elapsed_ms: 0,
        })
        .collect();
    // Longest expected first; display order is untouched.
    let mut order: Vec<usize> = (0..categories.len()).collect();
    order.sort_by(|a, b| rows[*b].weight.total_cmp(&rows[*a].weight).then(a.cmp(b)));

    let mut results: Vec<Option<CareCategoryScan>> = vec![None; count];
    let next = AtomicUsize::new(0);
    let mut current: Option<(CareCategoryId, String)> = None;
    let mut throttle = Throttle::new(EVENT_INTERVAL);
    on_event(snapshot(CarePhase::Scanning, &rows, &current, started));

    let (tx, rx) = mpsc::channel::<Msg>();
    for (i, category) in late.categories.iter().enumerate() {
        let skip = skip_flag(category.id());
        start_late_check(categories.len() + i, *category, is_admin, late.stop.clone(), skip, &tx);
    }
    std::thread::scope(|scope| {
        for _ in 0..workers.max(1) {
            let tx = tx.clone();
            let order = &order;
            let next = &next;
            let skip_flag = &skip_flag;
            let stop = stop.clone();
            scope.spawn(move || loop {
                let n = next.fetch_add(1, Ordering::SeqCst);
                let Some(&index) = order.get(n) else { break };
                let category = categories[index];
                let id = category.id();
                let skip = skip_flag(id);
                if stop.load(Ordering::SeqCst) || skip.load(Ordering::SeqCst) {
                    let reason = if stop.load(Ordering::SeqCst) { "stopped" } else { "skipped" };
                    let _ = tx.send(Msg::Done(index, CareCategoryScan::with_state(id, CareCategoryState::Skipped, Some(reason))));
                    continue;
                }
                let _ = tx.send(Msg::Started(index));
                let ctx = CareContext::new(is_admin, stop.clone(), skip, event_sink(tx.clone()));
                let scan = scan_one(category, &ctx);
                if tx.send(Msg::Done(index, scan)).is_err() {
                    break;
                }
            });
        }
        drop(tx);

        while rows.iter().any(|r| !r.late && r.status != CareRunStatus::Done) {
            let mut force = false;
            if stop.load(Ordering::SeqCst) {
                late.stop.store(true, Ordering::SeqCst);
            }
            match rx.recv_timeout(EVENT_INTERVAL) {
                Ok(Msg::Started(i)) => {
                    rows[i].status = CareRunStatus::Running;
                    rows[i].started = Some(Instant::now());
                    force = true;
                }
                // The check in the headline stays there until it is done; the others run beside it.
                Ok(Msg::Event(CareEvent::Current { category, text })) => {
                    if let Some((_, shown)) = current.as_mut().filter(|(c, _)| *c == category) {
                        *shown = text;
                    }
                }
                Ok(Msg::Event(CareEvent::Found { category, count })) => {
                    if let Some(row) = rows.iter_mut().find(|r| r.category == category && r.status == CareRunStatus::Running) {
                        row.count = count;
                    }
                }
                Ok(Msg::Done(i, scan)) => {
                    let row = &mut rows[i];
                    row.status = CareRunStatus::Done;
                    row.state = Some(scan.state);
                    row.count = issue_count(&scan);
                    row.elapsed_ms = scan.elapsed_ms;
                    if current.as_ref().is_some_and(|(c, _)| *c == row.category) {
                        current = None;
                    }
                    results[i] = Some(scan);
                    force = true;
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if current.is_none() {
                // The first running check (display order), before it has reported any text.
                current = rows
                    .iter()
                    .find(|r| !r.late && r.status == CareRunStatus::Running)
                    .map(|r| (r.category, String::new()));
            }
            if throttle.ready(Instant::now(), force) {
                on_event(snapshot(CarePhase::Scanning, &rows, &current, started));
            }
        }
    });

    let stopped = stop.load(Ordering::SeqCst);
    if stopped {
        late.stop.store(true, Ordering::SeqCst);
    }
    let left = if stopped { 0 } else { results.iter().filter(|r| r.is_none()).count() };
    let mut categories: Vec<CareCategoryScan> = results
        .into_iter()
        .zip(&rows)
        .map(|(result, row)| {
            result.unwrap_or_else(|| {
                if stopped {
                    CareCategoryScan::with_state(row.category, CareCategoryState::Skipped, Some("stopped"))
                } else {
                    CareCategoryScan::with_state(row.category, CareCategoryState::Checking, None)
                }
            })
        })
        .collect();
    categories.sort_by_key(|c| display_position(c.category));
    on_event(snapshot(CarePhase::Complete, &rows, &None, started));
    let report = CareScanReport {
        scan_id: uuid::Uuid::new_v4().to_string(),
        categories,
        is_admin,
        stopped,
        started_at_ms,
        elapsed_ms: started.elapsed().as_millis() as u64,
    };
    (report, (left > 0).then_some(PendingChecks { left, results: rx }))
}

fn display_position(id: CareCategoryId) -> usize {
    CareCategoryId::ALL.iter().position(|c| *c == id).unwrap_or(usize::MAX)
}

/// Put a late result into the report it belongs to.
fn merge_late_result(report: &mut CareScanReport, late: &CareLateResult) {
    if report.scan_id != late.scan_id {
        return;
    }
    report.elapsed_ms = late.elapsed_ms;
    if let Some(slot) = report.categories.iter_mut().find(|c| c.category == late.result.category) {
        *slot = late.result.clone();
    }
}

fn state_code(state: CareCategoryState) -> &'static str {
    match state {
        CareCategoryState::Clean => "clean",
        CareCategoryState::Issues => "issues",
        CareCategoryState::Attention => "attention",
        CareCategoryState::NotApplicable => "notApplicable",
        CareCategoryState::Skipped => "skipped",
        CareCategoryState::Failed => "failed",
        CareCategoryState::Checking => "checking",
    }
}

fn selected_categories(selected: &[CareCategoryId]) -> Vec<&'static dyn CareCategory> {
    let wanted: HashSet<CareCategoryId> = selected.iter().copied().collect();
    let by_id: HashMap<CareCategoryId, &'static dyn CareCategory> =
        registry().iter().map(|c| (c.id(), c.as_ref())).collect();
    CareCategoryId::ALL
        .iter()
        .filter(|id| wanted.contains(id))
        .filter_map(|id| by_id.get(id).copied())
        .collect()
}

/// Scan the selected categories (read-only). Display order follows `CareCategoryId::ALL`.
/// `on_late` gets the result of every check that the returned report lists as `checking`.
pub fn scan_care<E, L>(selected: &[CareCategoryId], on_event: E, on_late: L) -> CoreResult<CareScanReport>
where
    E: Fn(CareProgress) + Send + Sync,
    L: Fn(CareLateResult) + Send + 'static,
{
    let cats = selected_categories(selected);
    if cats.is_empty() {
        return Err(CoreError::InvalidInput("no care categories selected".into()));
    }
    let _guard = BusyGuard::acquire()?;
    let skips: HashMap<CareCategoryId, Arc<AtomicBool>> =
        cats.iter().map(|c| (c.id(), Arc::new(AtomicBool::new(false)))).collect();
    install_skips(&skips);
    let late_stop = renew_late_stop();

    let timings = load_timings();
    let weights: HashMap<CareCategoryId, f64> = cats
        .iter()
        .filter_map(|c| timings.get(c.id().as_str()).map(|w| (c.id(), *w)))
        .collect();
    let is_admin = pctoolkit_platform::is_user_admin();
    let (waited, late) = split_late(&cats);
    let waited: Vec<&dyn CareCategory> = waited.into_iter().map(|c| c as &dyn CareCategory).collect();
    let checks = LateChecks { categories: &late, stop: late_stop.clone() };
    let started = Instant::now();
    let (report, pending) = run_scan(&waited, checks, &weights, is_admin, stop_flag(), &skips, WORKERS, on_event);

    learn_timings(&report.categories);
    *LAST_SCAN.lock().unwrap_or_else(|e| e.into_inner()) = Some(report.clone());
    match pending {
        None => record_scan_history(&report),
        Some(pending) => {
            let finished = report.clone();
            std::thread::Builder::new()
                .name("care-late-results".into())
                .spawn(move || deliver_late_results(finished, pending, started, &late_stop, on_late))
                .map_err(|_| CoreError::OperationFailed("care late results thread".into()))?;
        }
    }
    Ok(report)
}

/// Checks the scan waits for, and those that may finish later. With nothing else to wait for, the
/// scan waits for the latter as well: an empty result list would help nobody.
fn split_late<'a>(cats: &[&'a dyn CareCategory]) -> (Vec<&'a dyn CareCategory>, Vec<&'a dyn CareCategory>) {
    if cats.iter().all(|c| c.can_finish_later()) {
        return (cats.to_vec(), Vec::new());
    }
    cats.iter().partition(|c| !c.can_finish_later())
}

/// Hand over each late result, then write the history record of the whole scan.
fn deliver_late_results<L>(
    mut report: CareScanReport,
    pending: PendingChecks,
    started: Instant,
    superseded: &AtomicBool,
    on_late: L,
) where
    L: Fn(CareLateResult),
{
    for result in pending {
        learn_timings(std::slice::from_ref(&result));
        let late =
            CareLateResult { scan_id: report.scan_id.clone(), result, elapsed_ms: started.elapsed().as_millis() as u64 };
        merge_late_result(&mut report, &late);
        if let Some(last) = LAST_SCAN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            merge_late_result(last, &late);
        }
        if !superseded.load(Ordering::SeqCst) {
            on_late(late);
        }
    }
    record_scan_history(&report);
}

fn record_scan_history(report: &CareScanReport) {
    let issues: u64 = report
        .categories
        .iter()
        .filter(|c| c.state == CareCategoryState::Issues)
        .map(issue_count)
        .sum();
    let bytes: u64 = report.categories.iter().flat_map(|c| c.items.iter()).filter_map(|i| i.bytes).sum();
    let failed = report.categories.iter().filter(|c| c.state == CareCategoryState::Failed).count() as u32;
    let detail_lines = report
        .categories
        .iter()
        .map(|c| {
            let name = code_label(c.category.as_str());
            let state = match c.state {
                CareCategoryState::Issues => match issue_count(c) {
                    1 => "1 item".to_string(),
                    n => format!("{n} items"),
                },
                other => code_label(state_code(other)).to_lowercase(),
            };
            match c.reason.as_deref() {
                Some(reason) => format!("{name}: {state} ({})", code_label(reason).to_lowercase()),
                None => format!("{name}: {state}"),
            }
        })
        .collect();
    append_history(HistoryWrite {
        category: "care".into(),
        title_key: "history.titles.care".into(),
        summary: format!(
            "Checked {} areas, found {issues} {}",
            report.categories.len(),
            if issues == 1 { "item" } else { "items" }
        ),
        started_at_ms: report.started_at_ms,
        finished_at_ms: history_now_ms(),
        outcome: if report.stopped {
            HistoryOutcome::Cancelled
        } else if failed > 0 {
            HistoryOutcome::CompletedWithWarnings
        } else {
            HistoryOutcome::Completed
        },
        planned_bytes: Some(bytes),
        result_bytes: None,
        selected_item_count: report.categories.len() as u32,
        // A scan changes nothing.
        affected_item_count: 0,
        failed_item_count: failed,
        detail_lines,
        action: "care_scan".into(),
        detail: Some(format!("elapsedMs={}", report.elapsed_ms)),
    });
}

// ---------------------------------------------------------------------------------------------
// Fix
// ---------------------------------------------------------------------------------------------

fn fix_one(category: &dyn CareCategory, ids: &[String], ctx: &CareContext) -> Vec<CareFixResult> {
    let id = category.id();
    let outcome = catch_unwind(AssertUnwindSafe(|| category.fix(ids, ctx)));
    let results = match outcome {
        Ok(Ok(results)) => results,
        Ok(Err(CoreError::OperationBusy)) => super::fix_all(id, ids, CareFixStatus::Skipped, Some("busy")),
        Ok(Err(CoreError::OperationCancelled)) => super::fix_all(id, ids, CareFixStatus::Skipped, Some("cancelled")),
        Ok(Err(CoreError::PermissionDenied)) => super::fix_all(id, ids, CareFixStatus::Skipped, Some("needsAdmin")),
        Ok(Err(_)) => super::fix_all(id, ids, CareFixStatus::Failed, Some("failed")),
        Err(_) => super::fix_all(id, ids, CareFixStatus::Failed, Some("panicked")),
    };
    normalize_results(id, ids, results)
}

/// Totals over fix results.
pub fn summarize_fix(results: Vec<CareFixResult>, stopped: bool, elapsed_ms: u64, after_action: CareAfterAction) -> CareFixReport {
    let count = |s: CareFixStatus| results.iter().filter(|r| r.status == s).count() as u64;
    CareFixReport {
        fixed: count(CareFixStatus::Fixed),
        partial: count(CareFixStatus::Partial),
        failed: count(CareFixStatus::Failed),
        skipped: count(CareFixStatus::Skipped),
        freed_bytes: results.iter().map(|r| r.freed_bytes).sum(),
        undoable: results.iter().filter(|r| r.undoable).count() as u64,
        results,
        stopped,
        elapsed_ms,
        after_action,
        after_action_error: None,
        after_action_delay_secs: None,
    }
}

/// Engine core of a fix with injectable categories. Categories run sequentially in display order
/// (fixers may share global resources such as the Deep Cleanup busy flag).
pub(crate) fn run_fix<E>(
    categories: &[&dyn CareCategory],
    plan: FixPlan,
    is_admin: bool,
    stop: Arc<AtomicBool>,
    skips: &HashMap<CareCategoryId, Arc<AtomicBool>>,
    on_event: E,
) -> (Vec<CareFixResult>, bool)
where
    E: Fn(CareProgress) + Send + Sync,
{
    let started = Instant::now();
    let by_id: HashMap<CareCategoryId, &dyn CareCategory> = categories.iter().map(|c| (c.id(), *c)).collect();
    let mut rows: Vec<Row> = plan
        .work
        .iter()
        .map(|(c, ids)| Row {
            category: *c,
            late: false,
            // Rough expected fix time; only used to interpolate the running row.
            weight: 500.0 + 50.0 * ids.len() as f64,
            status: CareRunStatus::Queued,
            state: None,
            count: 0,
            started: None,
            elapsed_ms: 0,
        })
        .collect();
    let mut results = plan.rejected;
    let mut throttle = Throttle::new(EVENT_INTERVAL);
    on_event(snapshot(CarePhase::Fixing, &rows, &None, started));

    for (index, (category, ids)) in plan.work.iter().enumerate() {
        let skip = skips.get(category).cloned().unwrap_or_else(|| Arc::new(AtomicBool::new(false)));
        let Some(handler) = by_id.get(category).copied() else {
            results.extend(super::fix_all(*category, ids, CareFixStatus::Skipped, Some("unknownItem")));
            rows[index].status = CareRunStatus::Done;
            rows[index].state = Some(CareCategoryState::Skipped);
            continue;
        };
        if stop.load(Ordering::SeqCst) || skip.load(Ordering::SeqCst) {
            results.extend(super::fix_all(*category, ids, CareFixStatus::Skipped, Some("cancelled")));
            rows[index].status = CareRunStatus::Done;
            rows[index].state = Some(CareCategoryState::Skipped);
            continue;
        }
        rows[index].status = CareRunStatus::Running;
        rows[index].started = Some(Instant::now());
        on_event(snapshot(CarePhase::Fixing, &rows, &None, started));

        let (tx, rx) = mpsc::channel::<CareEvent>();
        let tx = Mutex::new(tx);
        let sink: Arc<dyn Fn(CareEvent) + Send + Sync> = Arc::new(move |event| {
            let _ = tx.lock().unwrap_or_else(|e| e.into_inner()).send(event);
        });
        let ctx = CareContext::new(is_admin, stop.clone(), skip.clone(), sink);
        let mut current: Option<(CareCategoryId, String)> = None;
        let fixed = std::thread::scope(|scope| {
            // The worker owns the context, so the channel disconnects when the fix returns.
            let worker = scope.spawn(move || fix_one(handler, ids, &ctx));
            loop {
                match rx.recv_timeout(EVENT_INTERVAL) {
                    Ok(CareEvent::Current { category, text }) => current = Some((category, text)),
                    Ok(CareEvent::Found { count, .. }) => rows[index].count = count,
                    Err(mpsc::RecvTimeoutError::Timeout) => {}
                    Err(mpsc::RecvTimeoutError::Disconnected) => break,
                }
                if throttle.ready(Instant::now(), false) {
                    on_event(snapshot(CarePhase::Fixing, &rows, &current, started));
                }
            }
            worker
                .join()
                .unwrap_or_else(|_| super::fix_all(*category, ids, CareFixStatus::Failed, Some("panicked")))
        });
        let done = fixed.iter().filter(|r| matches!(r.status, CareFixStatus::Fixed | CareFixStatus::Partial)).count() as u64;
        let row = &mut rows[index];
        row.status = CareRunStatus::Done;
        row.count = done;
        row.elapsed_ms = row.started.map(|s| s.elapsed().as_millis() as u64).unwrap_or(0);
        row.state = Some(if done as usize == ids.len() {
            CareCategoryState::Clean
        } else if skip.load(Ordering::SeqCst) || stop.load(Ordering::SeqCst) {
            CareCategoryState::Skipped
        } else {
            // Some items were not fixed: the UI shows the attention mark for this row.
            CareCategoryState::Attention
        });
        results.extend(fixed);
        on_event(snapshot(CarePhase::Fixing, &rows, &None, started));
    }
    on_event(snapshot(CarePhase::Complete, &rows, &None, started));
    (results, stop.load(Ordering::SeqCst))
}

fn power_action(after: CareAfterAction) -> Option<PowerAction> {
    match after {
        CareAfterAction::None => None,
        CareAfterAction::Shutdown => Some(PowerAction::Shutdown),
        CareAfterAction::Restart => Some(PowerAction::Restart),
        CareAfterAction::Sleep => Some(PowerAction::Sleep),
        CareAfterAction::Hibernate => Some(PowerAction::Hibernate),
    }
}

/// Fix items of the last scan. Only ids are trusted; every category re-validates its items.
/// The optional after-action runs only after all fixes finished and only when not stopped.
pub fn fix_care<E>(request: CareFixRequest, on_event: E) -> CoreResult<CareFixReport>
where
    E: Fn(CareProgress) + Send + Sync,
{
    let _guard = BusyGuard::acquire()?;
    let scan = last_care_scan().ok_or_else(|| CoreError::InvalidInput("no care scan to fix".into()))?;
    let started = Instant::now();
    let started_at_ms = history_now_ms();
    let is_admin = pctoolkit_platform::is_user_admin();
    let plan = plan_fix(&scan, &request, is_admin);
    let skips: HashMap<CareCategoryId, Arc<AtomicBool>> =
        plan.work.iter().map(|(c, _)| (*c, Arc::new(AtomicBool::new(false)))).collect();
    install_skips(&skips);
    let cats: Vec<&dyn CareCategory> = registry().iter().map(|c| c.as_ref()).collect();
    let (results, stopped) = run_fix(&cats, plan, is_admin, stop_flag(), &skips, on_event);

    // Forget fixed items so a second fix of the same scan does not retry them.
    if let Some(last) = LAST_SCAN.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        let done: HashSet<(CareCategoryId, &str)> = results
            .iter()
            .filter(|r| r.status == CareFixStatus::Fixed)
            .map(|r| (r.category, r.item_id.as_str()))
            .collect();
        for cat in &mut last.categories {
            cat.items.retain(|i| !done.contains(&(cat.category, i.id.as_str())));
        }
    }

    let mut report = summarize_fix(results, stopped, started.elapsed().as_millis() as u64, request.after_action);
    record_fix_history(&report, started_at_ms, request.auto);
    if !stopped {
        // Shutdown / restart never fire instantly: schedule them with a grace period the UI can
        // cancel. Sleep / hibernate keep the session, so they run right away.
        let outcome = match request.after_action {
            CareAfterAction::Shutdown => {
                pctoolkit_platform::schedule_shutdown(CARE_AFTER_ACTION_DELAY_SECS).map(|_| true).map_err(|_| ())
            }
            CareAfterAction::Restart => {
                pctoolkit_platform::schedule_restart(CARE_AFTER_ACTION_DELAY_SECS).map(|_| true).map_err(|_| ())
            }
            other => match power_action(other) {
                Some(action) => execute_power(action).map(|_| false).map_err(|_| ()),
                None => Ok(false),
            },
        };
        match outcome {
            Ok(true) => report.after_action_delay_secs = Some(CARE_AFTER_ACTION_DELAY_SECS),
            Ok(false) => {}
            Err(()) => report.after_action_error = Some("failed".into()),
        }
    }
    Ok(report)
}

fn record_fix_history(report: &CareFixReport, started_at_ms: i64, auto: bool) {
    let mut per_category: BTreeMap<&'static str, [u64; 4]> = BTreeMap::new();
    for r in &report.results {
        let slot = per_category.entry(r.category.as_str()).or_default();
        match r.status {
            CareFixStatus::Fixed => slot[0] += 1,
            CareFixStatus::Partial => slot[1] += 1,
            CareFixStatus::Failed => slot[2] += 1,
            CareFixStatus::Skipped => slot[3] += 1,
        }
    }
    let detail_lines = per_category
        .iter()
        .map(|(c, [fixed, partial, failed, skipped])| {
            format!(
                "{}: {}",
                code_label(c),
                outcome_counts(&[
                    (*fixed as u64, "fixed"),
                    (*partial as u64, "partly fixed"),
                    (*failed as u64, "failed"),
                    (*skipped as u64, "skipped"),
                ])
            )
        })
        .collect();
    let selected = report.results.len() as u32;
    append_history(HistoryWrite {
        category: "care".into(),
        title_key: "history.titles.careFix".into(),
        summary: format!(
            "{}{}",
            if auto { "Auto fix: " } else { "" },
            outcome_counts(&[
                (report.fixed as u64, "fixed"),
                (report.partial as u64, "partly fixed"),
                (report.failed as u64, "failed"),
                (report.skipped as u64, "skipped"),
            ])
        ),
        started_at_ms,
        finished_at_ms: history_now_ms(),
        outcome: if report.stopped {
            HistoryOutcome::Cancelled
        } else if report.failed == 0 && report.partial == 0 {
            HistoryOutcome::Completed
        } else if report.fixed + report.partial > 0 {
            HistoryOutcome::CompletedWithWarnings
        } else {
            HistoryOutcome::Failed
        },
        planned_bytes: None,
        result_bytes: Some(report.freed_bytes),
        selected_item_count: selected,
        affected_item_count: (report.fixed + report.partial) as u32,
        failed_item_count: report.failed as u32,
        detail_lines,
        action: if auto { "care_fix_auto".into() } else { "care_fix".into() },
        detail: Some(format!("afterAction={:?}", report.after_action)),
    });
}

#[cfg(test)]
#[path = "engine_tests.rs"]
mod tests;
