use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

/// Default number of history entries kept (the newest win).
pub const HISTORY_DEFAULT_MAX: u32 = 100;
/// Upper bound for the user-chosen limit; keeps `history.json` small and fast to load.
pub const HISTORY_MAX_LIMIT: u32 = 1000;

/// User-adjustable history retention (`%LOCALAPPDATA%\PC Toolkit Pro\history-settings.json`).
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HistorySettings {
    /// Keep at most this many records; older ones are deleted when new ones arrive.
    pub max_records: u32,
}

impl Default for HistorySettings {
    fn default() -> Self {
        Self {
            max_records: HISTORY_DEFAULT_MAX,
        }
    }
}

/// Clamp to 1..=HISTORY_MAX_LIMIT.
pub fn normalize_history_settings(settings: HistorySettings) -> HistorySettings {
    HistorySettings {
        max_records: settings.max_records.clamp(1, HISTORY_MAX_LIMIT),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum HistoryOutcome {
    Completed,
    CompletedWithWarnings,
    Cancelled,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryRecord {
    pub id: String,
    /// Product entry: cleaner | deepCleaner | power
    pub category: String,
    /// i18n key for the primary title, e.g. history.titles.cleaner
    pub title_key: String,
    pub summary: String,
    pub started_at_ms: i64,
    pub finished_at_ms: i64,
    pub outcome: HistoryOutcome,
    pub planned_bytes: Option<u64>,
    pub result_bytes: Option<u64>,
    pub selected_item_count: u32,
    pub affected_item_count: u32,
    pub failed_item_count: u32,
    pub detail_lines: Vec<String>,
    /// Legacy-friendly fields kept for older callers / smoke tests.
    pub domain: String,
    pub action: String,
    pub success: bool,
    pub detail: Option<String>,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone)]
pub struct HistoryWrite {
    pub category: String,
    pub title_key: String,
    pub summary: String,
    pub started_at_ms: i64,
    pub finished_at_ms: i64,
    pub outcome: HistoryOutcome,
    pub planned_bytes: Option<u64>,
    pub result_bytes: Option<u64>,
    pub selected_item_count: u32,
    pub affected_item_count: u32,
    pub failed_item_count: u32,
    pub detail_lines: Vec<String>,
    pub action: String,
    pub detail: Option<String>,
}

static HISTORY: Mutex<Vec<HistoryRecord>> = Mutex::new(Vec::new());
static LOADED: Mutex<bool> = Mutex::new(false);
static SETTINGS: Mutex<Option<HistorySettings>> = Mutex::new(None);

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn history_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    let mut path = PathBuf::from(base);
    path.push("PC Toolkit Pro");
    path.push("history.json");
    Some(path)
}

fn settings_path() -> Option<PathBuf> {
    history_path().map(|p| p.with_file_name("history-settings.json"))
}

/// Current retention settings (cached; unreadable file → defaults).
pub fn history_settings() -> HistorySettings {
    let mut cached = SETTINGS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(settings) = *cached {
        return settings;
    }
    let settings = settings_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str::<HistorySettings>(&raw).ok())
        .map(normalize_history_settings)
        .unwrap_or_default();
    *cached = Some(settings);
    settings
}

/// Save retention settings and trim existing history to the new limit right away.
pub fn set_history_settings(settings: HistorySettings) -> HistorySettings {
    let settings = normalize_history_settings(settings);
    if let Some(path) = settings_path() {
        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(raw) = serde_json::to_string_pretty(&settings) {
            let _ = fs::write(path, raw);
        }
    }
    *SETTINGS.lock().unwrap_or_else(|e| e.into_inner()) = Some(settings);
    let mut guard = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut guard);
    if guard.len() > settings.max_records as usize {
        guard.truncate(settings.max_records as usize);
        persist(&guard);
    }
    settings
}

fn history_cap() -> usize {
    history_settings().max_records as usize
}

fn ensure_loaded(guard: &mut Vec<HistoryRecord>) {
    let mut loaded = LOADED.lock().unwrap_or_else(|e| e.into_inner());
    if *loaded {
        return;
    }
    *loaded = true;
    let Some(path) = history_path() else {
        return;
    };
    let Ok(raw) = fs::read_to_string(path) else {
        return;
    };
    if let Ok(items) = serde_json::from_str::<Vec<HistoryRecord>>(&raw) {
        *guard = items;
        guard.truncate(history_cap());
    }
}

fn persist(guard: &[HistoryRecord]) {
    let Some(path) = history_path() else {
        return;
    };
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(raw) = serde_json::to_string_pretty(guard) {
        let _ = fs::write(path, raw);
    }
}

/// Rich append used by product domains.
pub fn append_history(write: HistoryWrite) {
    let mut guard = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut guard);
    let success = matches!(
        write.outcome,
        HistoryOutcome::Completed | HistoryOutcome::CompletedWithWarnings
    );
    guard.insert(
        0,
        HistoryRecord {
            id: uuid::Uuid::new_v4().to_string(),
            category: write.category.clone(),
            title_key: write.title_key,
            summary: write.summary,
            started_at_ms: write.started_at_ms,
            finished_at_ms: write.finished_at_ms,
            outcome: write.outcome,
            planned_bytes: write.planned_bytes,
            result_bytes: write.result_bytes,
            selected_item_count: write.selected_item_count,
            affected_item_count: write.affected_item_count,
            failed_item_count: write.failed_item_count,
            detail_lines: write.detail_lines,
            domain: write.category,
            action: write.action,
            success,
            detail: write.detail,
            created_at: Utc::now(),
        },
    );
    guard.truncate(history_cap());
    persist(&guard);
}

/// Backward-compatible helper for simple callers / tests.
pub fn record_history(domain: &str, action: String, success: bool, detail: Option<String>) {
    let ts = now_ms();
    append_history(HistoryWrite {
        category: domain.to_string(),
        title_key: format!("history.titles.{domain}"),
        summary: detail.clone().unwrap_or_else(|| action.clone()),
        started_at_ms: ts,
        finished_at_ms: ts,
        outcome: if success {
            HistoryOutcome::Completed
        } else {
            HistoryOutcome::Failed
        },
        planned_bytes: None,
        result_bytes: None,
        selected_item_count: 0,
        affected_item_count: 0,
        failed_item_count: if success { 0 } else { 1 },
        detail_lines: detail.clone().into_iter().collect(),
        action,
        detail,
    });
}

pub fn list_history() -> Vec<HistoryRecord> {
    let mut guard = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut guard);
    guard.clone()
}

pub fn clear_history() {
    let mut guard = HISTORY.lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut guard);
    guard.clear();
    persist(&guard);
}

pub fn history_now_ms() -> i64 {
    now_ms()
}

/// How long a session lasted, for the summaries of tools that run until stopped:
/// "45 sec", "12 min 5 sec", "2 h 3 min".
pub(crate) fn session_length_text(started_at_ms: i64, finished_at_ms: i64) -> String {
    let seconds = (finished_at_ms - started_at_ms).max(0) / 1000;
    let (hours, minutes, seconds) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours} h {minutes} min")
    } else if minutes > 0 {
        format!("{minutes} min {seconds} sec")
    } else {
        format!("{seconds} sec")
    }
}

/// Counts that say something: `12 fixed, 1 failed`. Zeros are left out; all zeros reads `nothing changed`.
pub(crate) fn outcome_counts(counts: &[(u64, &str)]) -> String {
    let parts: Vec<String> = counts
        .iter()
        .filter(|(count, _)| *count > 0)
        .map(|(count, label)| format!("{count} {label}"))
        .collect();
    if parts.is_empty() {
        "nothing changed".into()
    } else {
        parts.join(", ")
    }
}

/// Turns a camelCase code into words for a history line: `windowsUpdate` → `Windows update`.
pub(crate) fn code_label(code: &str) -> String {
    let mut label = String::with_capacity(code.len() + 4);
    for (index, ch) in code.chars().enumerate() {
        if index == 0 {
            label.extend(ch.to_uppercase());
        } else if ch.is_uppercase() {
            label.push(' ');
            label.extend(ch.to_lowercase());
        } else {
            label.push(ch);
        }
    }
    label
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_labels_read_as_words() {
        assert_eq!(code_label("windowsUpdate"), "Windows update");
        assert_eq!(code_label("workingSet"), "Working set");
        assert_eq!(code_label("junk"), "Junk");
        assert_eq!(code_label(""), "");
    }

    #[test]
    fn outcome_counts_leave_out_zeros() {
        assert_eq!(outcome_counts(&[(12, "fixed"), (0, "failed"), (3, "skipped")]), "12 fixed, 3 skipped");
        assert_eq!(outcome_counts(&[(0, "fixed"), (0, "failed")]), "nothing changed");
    }

    #[test]
    fn history_limit_is_clamped_to_supported_range() {
        let n = |max_records| normalize_history_settings(HistorySettings { max_records }).max_records;
        assert_eq!(n(0), 1);
        assert_eq!(n(10), 10);
        assert_eq!(n(20), 20);
        assert_eq!(n(5000), HISTORY_MAX_LIMIT);
        assert_eq!(HistorySettings::default().max_records, HISTORY_DEFAULT_MAX);
    }

    #[test]
    fn session_lengths_use_the_two_largest_units() {
        assert_eq!(session_length_text(1_000, 1_400), "0 sec");
        assert_eq!(session_length_text(0, 45_900), "45 sec");
        assert_eq!(session_length_text(0, 725_000), "12 min 5 sec");
        assert_eq!(session_length_text(0, 7_380_000), "2 h 3 min");
        assert_eq!(session_length_text(5_000, 1_000), "0 sec", "a clock that went back is not negative");
    }
}
