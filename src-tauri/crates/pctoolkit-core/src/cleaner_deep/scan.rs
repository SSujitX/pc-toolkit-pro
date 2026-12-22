//! Parallel, read-only scan of every catalog rule and provider.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant, SystemTime};

use super::catalog::{catalog, CatalogRule, RuleKind};
use super::provider::{registered_providers, DeepCleanupProvider, ProviderContext};
use super::resolve::{ownership_exclusions, resolve_catalog};
use super::safety::SafetyContext;
use super::special::{measure_special, SpecialAvailability, SpecialContext, SpecialKind, SpecialMeasure};
use super::walk::{measure_all, Measure, MeasureEvents, MeasureTally, WalkSpec, MAX_ENTRIES_PER_RULE};
use super::{
    DeepCleanupGroup, DeepCleanupLateResult, DeepCleanupProgress, DeepCleanupRuleExtras, DeepCleanupRuleResult,
    DeepCleanupRuleStatus, DeepCleanupScan, DeepCleanupScanReason, LateResultFn,
};
use crate::cleaner::{check_cancel, operation_generation, CANCELLED};
use crate::shared::{CoreError, CoreResult};

const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);
/// How long the scan still waits for tools once every file is measured. Tools start together
/// with the file scan, so a short scan gives them `TOOL_MINIMUM` from the start instead.
const TOOL_GRACE: Duration = Duration::from_millis(300);
const TOOL_MINIMUM: Duration = Duration::from_millis(1500);

/// Lowercase image names of `names` that are running now. A failed probe is
/// treated as "none running"; execution still counts locked files honestly.
pub(super) fn running_process_set(names: &BTreeSet<String>) -> HashSet<String> {
    if names.is_empty() {
        return HashSet::new();
    }
    let list: Vec<String> = names.iter().cloned().collect();
    pctoolkit_platform::probe_running_processes(&list)
        .map(|groups| {
            groups
                .into_iter()
                .filter(|g| g.process_count > 0)
                .map(|g| g.image_name.to_lowercase())
                .collect()
        })
        .unwrap_or_default()
}

pub(super) fn catalog_or_error() -> CoreResult<&'static [CatalogRule]> {
    catalog().map_err(|issues| {
        CoreError::OperationFailed(format!("deep cleanup catalog invalid ({} issues)", issues.len()))
    })
}

/// Pure status decision for one scanned rule.
pub(super) fn scan_status(applicable: bool, files: u64, running: bool, limited: bool) -> DeepCleanupRuleStatus {
    if !applicable {
        DeepCleanupRuleStatus::NotApplicable
    } else if files == 0 {
        DeepCleanupRuleStatus::Clean
    } else if running {
        DeepCleanupRuleStatus::RequiresClose
    } else if limited {
        DeepCleanupRuleStatus::Limited
    } else {
        DeepCleanupRuleStatus::Found
    }
}

pub(super) fn running_for(rule: &CatalogRule, running: &HashSet<String>) -> Vec<String> {
    rule.spec
        .processes
        .iter()
        .filter(|p| running.contains(&p.to_lowercase()))
        .cloned()
        .collect()
}

/// Smart selection: recommended, has data, and will not be skipped for elevation.
pub(super) fn initial_selection(recommended: bool, has_data: bool, needs_admin: bool) -> bool {
    recommended && has_data && !needs_admin
}

fn rule_result(
    rule: &CatalogRule,
    tally: MeasureTally,
    applicable: bool,
    refused: u32,
    running: Vec<String>,
    is_admin: bool,
) -> DeepCleanupRuleResult {
    let status = scan_status(applicable, tally.files, !running.is_empty(), tally.limited);
    let has_data = tally.bytes > 0
        && matches!(
            status,
            DeepCleanupRuleStatus::Found | DeepCleanupRuleStatus::Limited | DeepCleanupRuleStatus::RequiresClose
        );
    let needs_admin = rule.spec.requires_elevation && !is_admin;
    DeepCleanupRuleResult {
        id: rule.spec.id.clone(),
        group: rule.spec.group,
        name_key: rule.spec.name_key.clone(),
        detail_key: rule.spec.detail_key.clone(),
        risk: rule.spec.risk,
        bytes: if has_data { tally.bytes } else { 0 },
        item_count: if has_data { tally.files } else { 0 },
        recommended: rule.spec.recommended,
        selected: initial_selection(rule.spec.recommended, has_data, needs_admin),
        status,
        related_processes: rule.spec.processes.clone(),
        running_processes: running,
        requires_elevation: rule.spec.requires_elevation,
        needs_admin,
        limited: tally.limited,
        refused_roots: refused,
        extras: DeepCleanupRuleExtras::default(),
    }
}

enum Msg {
    /// One file rule is measured.
    Files,
    Provider(usize, CoreResult<Vec<DeepCleanupRuleResult>>),
    /// A tool or Windows handler (catalog index) answered.
    Special(usize, SpecialMeasure),
}

/// Live numbers for the progress card, written by every worker without waiting.
struct Live {
    files: AtomicU64,
    bytes: AtomicU64,
    /// Catalog index of the rule read last; `usize::MAX` outside the catalog.
    rule: AtomicUsize,
    path: Mutex<PathBuf>,
    /// The shown path is still unread; cleared by the reader, so workers copy one path per tick.
    path_is_new: AtomicBool,
}

impl Live {
    fn new() -> Self {
        Self {
            files: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            rule: AtomicUsize::new(usize::MAX),
            path: Mutex::new(PathBuf::new()),
            path_is_new: AtomicBool::new(false),
        }
    }

    fn saw(&self, rule: usize, path: &Path, files: u64, bytes: u64) {
        self.files.fetch_add(files, Ordering::Relaxed);
        self.bytes.fetch_add(bytes, Ordering::Relaxed);
        if !self.path_is_new.swap(true, Ordering::Relaxed) {
            self.rule.store(rule, Ordering::Relaxed);
            if let Ok(mut shown) = self.path.try_lock() {
                *shown = path.to_path_buf();
            }
        }
    }

    fn path(&self) -> String {
        self.path_is_new.store(false, Ordering::Relaxed);
        self.path.lock().map(|p| p.display().to_string()).unwrap_or_default()
    }
}

/// Files counted by the last full scan, to judge how far the next one is.
static LAST_SCAN_FILES: AtomicU64 = AtomicU64::new(0);
/// Progress is reported in these steps; the last ones are kept for the end of the scan.
const PROGRESS_STEPS: u64 = 1000;
const PROGRESS_FILES_END: u64 = 970;

/// How far the scan is, judged by files. Finished rules say little: most end at once and one huge
/// cache takes nearly all the time, so a bar that counts them would seem stuck. The first scan
/// has nothing to compare with and approaches the end more slowly the more files it finds.
fn scan_steps(files: u64, last_files: u64) -> u64 {
    const FIRST_SCAN_HALFWAY: u64 = 100_000;
    let whole = if last_files > 0 { last_files.max(files) } else { files + FIRST_SCAN_HALFWAY };
    PROGRESS_FILES_END * files / whole
}

fn special_result(rule: &CatalogRule, measured: SpecialMeasure, running: Vec<String>, is_admin: bool) -> DeepCleanupRuleResult {
    let tally = MeasureTally {
        bytes: measured.bytes,
        files: measured.items,
        ..MeasureTally::default()
    };
    let applicable = !matches!(measured.availability, SpecialAvailability::NotApplicable(_));
    let mut result = rule_result(rule, tally, applicable, 0, running, is_admin);
    result.extras.artifacts = measured.artifacts;
    match measured.availability {
        SpecialAvailability::Measured => {}
        SpecialAvailability::Unmeasured(reason) => {
            result.status = DeepCleanupRuleStatus::Unmeasured;
            result.selected = false;
            result.extras.reason = Some(reason);
        }
        SpecialAvailability::NotApplicable(reason) => result.extras.reason = reason,
    }
    result
}

/// Starts one tool measurement on a thread of its own. It is not joined: a tool that hangs must
/// not be able to hold up the scan.
fn start_special(rule: usize, kind: SpecialKind, ctx: SpecialContext, tx: mpsc::Sender<Msg>) {
    let failed = tx.clone();
    let spawned = std::thread::Builder::new().name("deep-cleanup-tool".into()).spawn(move || {
        let measured = measure_special(kind, &ctx);
        let _ = tx.send(Msg::Special(rule, measured));
    });
    if spawned.is_err() {
        let _ = failed.send(Msg::Special(rule, SpecialMeasure::unmeasured(DeepCleanupScanReason::Failed)));
    }
}

/// The scan is over, but these tools have not answered yet.
struct LateTools {
    rx: mpsc::Receiver<Msg>,
    waiting: BTreeSet<usize>,
    stop: Arc<AtomicBool>,
    generation: u64,
    rules: &'static [CatalogRule],
    running: HashSet<String>,
    is_admin: bool,
}

impl LateTools {
    /// Reports every remaining tool exactly once: its size, or that it took too long when the
    /// next operation started first (a tool must never measure while something is being cleaned).
    fn finish(mut self, still_current: &dyn Fn() -> bool, on_late: &LateResultFn) {
        let report = |rule: usize, measured: SpecialMeasure| {
            let spec = &self.rules[rule];
            on_late(DeepCleanupLateResult {
                scan_id: self.generation,
                rule: special_result(spec, measured, running_for(spec, &self.running), self.is_admin),
            });
        };
        while !self.waiting.is_empty() && still_current() {
            match self.rx.recv_timeout(PROGRESS_INTERVAL) {
                Ok(Msg::Special(rule, measured)) => {
                    if self.waiting.remove(&rule) {
                        report(rule, measured);
                    }
                }
                Ok(_) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        self.stop.store(true, Ordering::Relaxed);
        for rule in &self.waiting {
            report(*rule, SpecialMeasure::unmeasured(DeepCleanupScanReason::TimedOut));
        }
    }
}

/// Groups that can hold rules (catalog + providers), in display order.
pub(super) fn available_groups(
    rules: &[CatalogRule],
    providers: &[&'static dyn DeepCleanupProvider],
) -> Vec<DeepCleanupGroup> {
    let mut groups: BTreeSet<DeepCleanupGroup> = rules.iter().map(|r| r.spec.group).collect();
    for provider in providers {
        groups.extend(provider.groups().iter().copied());
    }
    groups.into_iter().collect()
}

pub(super) fn run<F>(on_progress: F, on_late: Option<LateResultFn>) -> CoreResult<DeepCleanupScan>
where
    F: FnMut(DeepCleanupProgress),
{
    run_filtered(None, on_progress, on_late)
}

/// Scan catalog rules whose group is in `only_groups` (providers are skipped), or
/// everything when `only_groups` is `None`. Ownership exclusions are still computed
/// over the whole catalog so a filtered scan measures exactly what a full scan would.
///
/// The scan never waits long for a tool (docker, conda, rustup, Windows handlers). One that has
/// not answered shortly after the files are done is returned as `unmeasured`; with `on_late` its
/// result follows through that callback.
pub(super) fn run_filtered<F>(
    only_groups: Option<&[DeepCleanupGroup]>,
    mut on_progress: F,
    on_late: Option<LateResultFn>,
) -> CoreResult<DeepCleanupScan>
where
    F: FnMut(DeepCleanupProgress),
{
    let started = Instant::now();
    let generation = operation_generation();
    let rules = catalog_or_error()?;
    let in_scope = |rule: &CatalogRule| only_groups.is_none_or(|groups| groups.contains(&rule.spec.group));
    let providers = if only_groups.is_some() { Vec::new() } else { registered_providers() };
    let is_admin = pctoolkit_platform::is_user_admin();

    let live = Live::new();
    let last_files = if only_groups.is_none() { LAST_SCAN_FILES.load(Ordering::Relaxed) } else { 0 };
    let mut progress = |waiting_for: Option<usize>| {
        let files = live.files.load(Ordering::Relaxed);
        // Only tools are left: name the tool instead of the last file that was read.
        let shown = waiting_for.unwrap_or_else(|| live.rule.load(Ordering::Relaxed));
        let rule = rules.get(shown).map(|r| &r.spec);
        on_progress(DeepCleanupProgress {
            phase: "scanning".into(),
            current_path: if waiting_for.is_some() { String::new() } else { live.path() },
            items_scanned: files,
            bytes_scanned: live.bytes.load(Ordering::Relaxed),
            elapsed_ms: started.elapsed().as_millis() as u64,
            message: rule.map_or_else(|| "deepCleaner.preparing".into(), |r| r.name_key.clone()),
            current: if waiting_for.is_some() { PROGRESS_FILES_END } else { scan_steps(files, last_files) },
            total: PROGRESS_STEPS,
            rule_id: rule.map(|r| r.id.clone()),
        });
    };
    progress(None);

    let (tx, rx) = mpsc::channel::<Msg>();
    let stop = Arc::new(AtomicBool::new(false));
    // Tools start first and run next to the file scan, so most have answered when it ends.
    let mut waiting: BTreeSet<usize> = BTreeSet::new();
    for (index, rule) in rules.iter().enumerate().filter(|(_, rule)| in_scope(rule)) {
        if let RuleKind::Special(kind) = rule.kind {
            waiting.insert(index);
            start_special(index, kind, SpecialContext::new(is_admin, Arc::clone(&stop)), tx.clone());
        }
    }

    let safety = SafetyContext::from_env();
    let mut process_names: BTreeSet<String> = rules
        .iter()
        .filter(|r| in_scope(r))
        .flat_map(|r| r.spec.processes.iter().cloned())
        .collect();
    for provider in &providers {
        process_names.extend(provider.processes());
    }
    let running = running_process_set(&process_names);

    let resolved = resolve_catalog(rules);
    let excluded = ownership_exclusions(&resolved);
    check_cancel()?;

    let file_rules: Vec<usize> = (0..rules.len())
        .filter(|&i| in_scope(&rules[i]) && matches!(rules[i].kind, RuleKind::Files))
        .collect();
    let measures: Vec<Measure<'_>> = file_rules
        .iter()
        .map(|&i| {
            let spec = WalkSpec { matcher: &rules[i].spec.matcher, excluded: &excluded[i] };
            Measure::new(spec, resolved[i].roots.clone())
        })
        .collect();

    let mut files_left = file_rules.len() + providers.len();
    let mut specials: BTreeMap<usize, SpecialMeasure> = BTreeMap::new();
    let mut provided: Vec<Vec<DeepCleanupRuleResult>> = vec![Vec::new(); providers.len()];

    std::thread::scope(|scope| {
        let (live, running, safety, measures) = (&live, &running, &safety, &measures);
        for (index, provider) in providers.iter().enumerate() {
            let tx = tx.clone();
            scope.spawn(move || {
                let report = |_: &str, path: &Path, files: u64, bytes: u64| live.saw(usize::MAX, path, files, bytes);
                let results = provider.scan(&ProviderContext::new(is_admin, running, safety, &report));
                let _ = tx.send(Msg::Provider(index, results));
            });
        }
        let file_rules = &file_rules;
        scope.spawn(move || {
            let events = MeasureEvents {
                on_folder: &|m, folder, files, bytes| live.saw(file_rules[m], folder, files, bytes),
                on_done: &|_| {
                    let _ = tx.send(Msg::Files);
                },
            };
            measure_all(measures, MAX_ENTRIES_PER_RULE, SystemTime::now(), &events);
        });

        let mut last_emit = Instant::now();
        let mut files_done_at = None;
        loop {
            if files_left == 0 {
                let since = *files_done_at.get_or_insert_with(Instant::now);
                let patience_over = since.elapsed() >= TOOL_GRACE && started.elapsed() >= TOOL_MINIMUM;
                if waiting.is_empty() || patience_over || CANCELLED.load(Ordering::Relaxed) {
                    break;
                }
            }
            match rx.recv_timeout(PROGRESS_INTERVAL) {
                Ok(Msg::Files) => files_left -= 1,
                // A failing provider must not sink the whole scan.
                Ok(Msg::Provider(index, results)) => {
                    files_left -= 1;
                    provided[index] = results.unwrap_or_default();
                }
                Ok(Msg::Special(index, measured)) => {
                    waiting.remove(&index);
                    specials.insert(index, measured);
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
            if last_emit.elapsed() >= PROGRESS_INTERVAL {
                last_emit = Instant::now();
                progress((files_left == 0).then(|| waiting.first().copied()).flatten());
            }
        }
    });

    if waiting.is_empty() || on_late.is_none() || CANCELLED.load(Ordering::Relaxed) {
        stop.store(true, Ordering::Relaxed);
    }
    check_cancel()?;
    if only_groups.is_none() {
        LAST_SCAN_FILES.store(live.files.load(Ordering::Relaxed), Ordering::Relaxed);
    }

    let unanswered = if on_late.is_some() { DeepCleanupScanReason::Measuring } else { DeepCleanupScanReason::TimedOut };
    let mut rules_out: Vec<DeepCleanupRuleResult> = Vec::new();
    let mut measured_files = file_rules.iter().zip(&measures).peekable();
    for (index, rule) in rules.iter().enumerate().filter(|(_, rule)| in_scope(rule)) {
        let running = running_for(rule, &running);
        if let Some((_, measure)) = measured_files.next_if(|(i, _)| **i == index) {
            let roots = &resolved[index];
            rules_out.push(rule_result(rule, measure.tally(), !roots.roots.is_empty(), roots.refused, running, is_admin));
        } else {
            let measured = specials.remove(&index).unwrap_or_else(|| SpecialMeasure::unmeasured(unanswered));
            rules_out.push(special_result(rule, measured, running, is_admin));
        }
    }
    rules_out.extend(provided.into_iter().flatten());

    if let (Some(on_late), false) = (on_late, waiting.is_empty()) {
        let late = LateTools { rx, waiting, stop, generation, rules, running: running.clone(), is_admin };
        let _ = std::thread::Builder::new().name("deep-cleanup-late".into()).spawn(move || {
            late.finish(&|| operation_generation() == generation, &on_late);
        });
    }

    let (items, bytes) = rules_out
        .iter()
        .fold((0u64, 0u64), |(i, b), r| (i + r.item_count, b + r.bytes));
    on_progress(DeepCleanupProgress {
        phase: "complete".into(),
        current_path: String::new(),
        items_scanned: items,
        bytes_scanned: bytes,
        elapsed_ms: started.elapsed().as_millis() as u64,
        message: "complete".into(),
        current: PROGRESS_STEPS,
        total: PROGRESS_STEPS,
        rule_id: None,
    });
    Ok(DeepCleanupScan {
        scan_id: generation,
        groups: available_groups(rules, &providers),
        rules: rules_out,
        is_admin,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn smart_selection_skips_items_that_need_admin() {
        assert!(initial_selection(true, true, false));
        assert!(!initial_selection(true, true, true));
        assert!(!initial_selection(true, false, false));
        assert!(!initial_selection(false, true, false));
    }

    #[test]
    fn the_bar_follows_the_files_and_never_reaches_the_end_early() {
        assert_eq!(scan_steps(0, 0), 0);
        assert_eq!(scan_steps(0, 500), 0);
        assert_eq!(scan_steps(250, 500), PROGRESS_FILES_END / 2);
        // More files than last time: wait at the end instead of running past it.
        assert_eq!(scan_steps(900, 500), PROGRESS_FILES_END);
        let first: Vec<u64> = [0, 1_000, 100_000, 900_000, 5_000_000].map(|files| scan_steps(files, 0)).to_vec();
        assert!(first.windows(2).all(|pair| pair[0] < pair[1]), "{first:?}");
        assert!(first[4] < PROGRESS_FILES_END);
    }

    #[test]
    fn late_tools_report_once_and_stop_when_something_else_starts() {
        let rules = catalog().expect("valid catalog");
        let tools: Vec<usize> = (0..rules.len()).filter(|&i| matches!(rules[i].kind, RuleKind::Special(_))).take(2).collect();
        let run = |still_current: bool, answer: bool| {
            let (tx, rx) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            if answer {
                for &tool in &tools {
                    tx.send(Msg::Special(tool, SpecialMeasure::unmeasured(DeepCleanupScanReason::Failed))).unwrap();
                }
            }
            let late = LateTools {
                rx,
                waiting: tools.iter().copied().collect(),
                stop: Arc::clone(&stop),
                generation: 7,
                rules,
                running: HashSet::new(),
                is_admin: false,
            };
            let (out_tx, out) = mpsc::channel();
            late.finish(&|| still_current, &(Box::new(move |r| out_tx.send(r).unwrap()) as LateResultFn));
            drop(tx);
            assert!(stop.load(Ordering::Relaxed), "tools are told to stop at the end");
            out.iter()
                .map(|r: DeepCleanupLateResult| {
                    assert_eq!(r.scan_id, 7);
                    (r.rule.id, r.rule.extras.reason)
                })
                .collect::<Vec<_>>()
        };
        let ids: Vec<String> = tools.iter().map(|&i| rules[i].spec.id.clone()).collect();
        let expected = |reason| ids.iter().map(|id| (id.clone(), Some(reason))).collect::<Vec<_>>();
        assert_eq!(run(true, true), expected(DeepCleanupScanReason::Failed), "the tool's own answer is passed on");
        // Another scan or cleanup has started: nothing is waited for, every row gets an end.
        assert_eq!(run(false, false), expected(DeepCleanupScanReason::TimedOut));
    }

    #[test]
    fn scan_status_precedence() {
        use DeepCleanupRuleStatus::*;
        assert_eq!(scan_status(false, 10, true, true), NotApplicable);
        assert_eq!(scan_status(true, 0, true, false), Clean);
        assert_eq!(scan_status(true, 3, true, true), RequiresClose);
        assert_eq!(scan_status(true, 3, false, true), Limited);
        assert_eq!(scan_status(true, 3, false, false), Found);
    }

    /// Read-only scan of this machine. `cargo test -p pctoolkit-core -- --ignored scan_smoke`
    #[test]
    #[ignore]
    fn scan_smoke_on_this_machine() {
        let started = Instant::now();
        let mut events = 0u32;
        let (late_tx, late_rx) = mpsc::channel();
        let on_late: LateResultFn = Box::new(move |late| {
            let _ = late_tx.send((late.rule.id, late.rule.status, late.rule.bytes));
        });
        let scan = run(|_| events += 1, Some(on_late)).expect("scan");
        let total_ms = started.elapsed().as_millis();
        assert!(events >= 2);
        let mut projects = 0usize;
        let mut ai = 0usize;
        for rule in &scan.rules {
            match rule.group {
                // Item-level results: counted only, no names or paths in the log.
                DeepCleanupGroup::Projects => projects += 1,
                DeepCleanupGroup::Ai if rule.extras.display_name.is_some() => ai += 1,
                _ => println!(
                    "{:<34} {:?} files={} bytes={} refused={} limited={} running={:?} reason={:?} artifacts={}",
                    rule.id,
                    rule.status,
                    rule.item_count,
                    rule.bytes,
                    rule.refused_roots,
                    rule.limited,
                    rule.running_processes,
                    rule.extras.reason,
                    rule.extras.artifacts.len()
                ),
            }
        }
        println!(
            "projects={projects} aiModels={ai} rules={} isAdmin={} totalMs={}",
            scan.rules.len(),
            scan.is_admin,
            total_ms
        );
        for (id, status, bytes) in late_rx {
            println!("late {id} {status:?} bytes={bytes} afterMs={}", started.elapsed().as_millis());
        }
    }

    #[test]
    fn groups_are_data_driven() {
        let rules = catalog().expect("valid catalog");
        let groups = available_groups(rules, &[]);
        assert!(groups.contains(&DeepCleanupGroup::System));
        assert!(groups.contains(&DeepCleanupGroup::Development));
        // Projects come only from the projects provider.
        assert!(!groups.contains(&DeepCleanupGroup::Projects));
        let with_providers = available_groups(rules, &registered_providers());
        assert!(with_providers.contains(&DeepCleanupGroup::Projects));
        assert!(with_providers.contains(&DeepCleanupGroup::Ai));
        let mut sorted = groups.clone();
        sorted.sort();
        assert_eq!(groups, sorted, "display order follows the enum order");
    }
}
