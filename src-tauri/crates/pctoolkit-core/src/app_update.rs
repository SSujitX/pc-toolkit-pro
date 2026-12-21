//! Background update check: user preferences and the check schedule.
//!
//! Preferences live in `%LOCALAPPDATA%\PC Toolkit Pro\update-settings.json` (unreadable →
//! defaults: automatic checks on, nothing skipped). The schedule is pure wall-clock arithmetic
//! so it survives sleep / hibernate (a check is due right after resume) and can be tested; the
//! shell adapter owns the network call through the Tauri updater plugin.

use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::shared::{CoreError, CoreResult};

/// First automatic check after launch: late enough to stay out of startup, early enough that a
/// user who opens the app to update sees it within a few seconds of looking.
pub const FIRST_CHECK_DELAY_MS: u64 = 15_000;
/// Interval between successful automatic checks.
pub const CHECK_INTERVAL_MS: u64 = 6 * 60 * 60 * 1000;
/// Back-off after consecutive failures (offline, GitHub unavailable); the last step repeats.
pub const RETRY_DELAYS_MS: [u64; 3] = [5 * 60 * 1000, 15 * 60 * 1000, 60 * 60 * 1000];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct UpdatePreferences {
    /// Check GitHub Releases in the background and announce a newer signed build.
    pub auto_check: bool,
    /// A version the user chose to skip: automatic checks stay quiet about it (a newer one is
    /// still announced, and a manual check always shows what it finds).
    pub skipped_version: Option<String>,
}

impl Default for UpdatePreferences {
    fn default() -> Self {
        Self { auto_check: true, skipped_version: None }
    }
}

fn preferences_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("PC Toolkit Pro").join("update-settings.json"))
}

pub fn load_update_preferences() -> UpdatePreferences {
    preferences_path()
        .and_then(|p| fs::read_to_string(p).ok())
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

pub fn save_update_preferences(preferences: UpdatePreferences) -> CoreResult<UpdatePreferences> {
    let preferences = UpdatePreferences {
        skipped_version: preferences
            .skipped_version
            .map(|v| normalize_version(&v).to_string())
            .filter(|v| !v.is_empty()),
        ..preferences
    };
    let path = preferences_path().ok_or_else(|| CoreError::OperationFailed("update settings path".into()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    }
    let raw = serde_json::to_string_pretty(&preferences).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    fs::write(path, raw).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    Ok(preferences)
}

/// `v3.1.0` and `3.1.0` name the same release.
fn normalize_version(version: &str) -> &str {
    let trimmed = version.trim();
    trimmed.strip_prefix(['v', 'V']).unwrap_or(trimmed)
}

/// Whether an automatic check should announce `found` (the updater only reports newer builds).
pub fn should_announce(found: &str, preferences: &UpdatePreferences) -> bool {
    match preferences.skipped_version.as_deref() {
        Some(skipped) => normalize_version(skipped) != normalize_version(found),
        None => true,
    }
}

/// When the next automatic check runs (Unix milliseconds, wall clock).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct UpdateCheckSchedule {
    due_ms: u64,
    failures: u32,
}

impl UpdateCheckSchedule {
    pub fn new(now_ms: u64) -> Self {
        Self { due_ms: now_ms.saturating_add(FIRST_CHECK_DELAY_MS), failures: 0 }
    }

    pub fn due_ms(&self) -> u64 {
        self.due_ms
    }

    /// Due when the time has come, or when the clock moved back so far that the due time is
    /// more than two intervals away (a large clock correction must not postpone checks for
    /// days; a small one must not cause an early re-check).
    pub fn is_due(&self, now_ms: u64) -> bool {
        now_ms >= self.due_ms || now_ms.saturating_add(2 * CHECK_INTERVAL_MS) < self.due_ms
    }

    pub fn record_success(&mut self, now_ms: u64) {
        self.failures = 0;
        self.due_ms = now_ms.saturating_add(CHECK_INTERVAL_MS);
    }

    pub fn record_failure(&mut self, now_ms: u64) {
        let step = (self.failures as usize).min(RETRY_DELAYS_MS.len() - 1);
        self.failures = self.failures.saturating_add(1);
        self.due_ms = now_ms.saturating_add(RETRY_DELAYS_MS[step]);
    }

    /// Automatic checks were just turned back on: check soon instead of waiting out the interval.
    pub fn request_soon(&mut self, now_ms: u64) {
        self.failures = 0;
        self.due_ms = self.due_ms.min(now_ms.saturating_add(FIRST_CHECK_DELAY_MS));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_700_000_000_000;

    #[test]
    fn first_check_waits_for_startup_delay() {
        let schedule = UpdateCheckSchedule::new(NOW);
        assert!(!schedule.is_due(NOW));
        assert!(!schedule.is_due(NOW + FIRST_CHECK_DELAY_MS - 1));
        assert!(schedule.is_due(NOW + FIRST_CHECK_DELAY_MS));
    }

    #[test]
    fn success_waits_a_full_interval() {
        let mut schedule = UpdateCheckSchedule::new(NOW);
        schedule.record_success(NOW);
        assert!(!schedule.is_due(NOW + CHECK_INTERVAL_MS - 1));
        assert!(schedule.is_due(NOW + CHECK_INTERVAL_MS));
    }

    #[test]
    fn resume_after_sleep_is_due_immediately() {
        let mut schedule = UpdateCheckSchedule::new(NOW);
        schedule.record_success(NOW);
        // The thread slept through the due time (machine suspended for a day).
        assert!(schedule.is_due(NOW + 24 * 60 * 60 * 1000));
    }

    #[test]
    fn failures_back_off_and_cap() {
        let mut schedule = UpdateCheckSchedule::new(NOW);
        schedule.record_failure(NOW);
        assert_eq!(schedule.due_ms(), NOW + RETRY_DELAYS_MS[0]);
        schedule.record_failure(NOW);
        assert_eq!(schedule.due_ms(), NOW + RETRY_DELAYS_MS[1]);
        schedule.record_failure(NOW);
        schedule.record_failure(NOW);
        assert_eq!(schedule.due_ms(), NOW + RETRY_DELAYS_MS[2]);
        schedule.record_success(NOW);
        schedule.record_failure(NOW);
        assert_eq!(schedule.due_ms(), NOW + RETRY_DELAYS_MS[0]);
    }

    #[test]
    fn clock_moving_far_back_makes_check_due() {
        let mut schedule = UpdateCheckSchedule::new(NOW);
        schedule.record_success(NOW);
        assert!(!schedule.is_due(NOW - 60_000));
        assert!(!schedule.is_due(NOW - CHECK_INTERVAL_MS));
        assert!(schedule.is_due(NOW - 2 * CHECK_INTERVAL_MS));
    }

    #[test]
    fn request_soon_never_postpones() {
        let mut schedule = UpdateCheckSchedule::new(NOW);
        schedule.record_success(NOW);
        schedule.request_soon(NOW + 1_000);
        assert_eq!(schedule.due_ms(), NOW + 1_000 + FIRST_CHECK_DELAY_MS);
        let mut early = UpdateCheckSchedule::new(NOW);
        early.request_soon(NOW + 5_000);
        assert_eq!(early.due_ms(), NOW + FIRST_CHECK_DELAY_MS);
    }

    #[test]
    fn skipped_version_is_quiet_but_newer_is_announced() {
        let preferences = UpdatePreferences { auto_check: true, skipped_version: Some("v3.1.0".into()) };
        assert!(!should_announce("3.1.0", &preferences));
        assert!(!should_announce("v3.1.0", &preferences));
        assert!(should_announce("3.2.0", &preferences));
        assert!(should_announce("3.1.0", &UpdatePreferences::default()));
    }

    #[test]
    fn unknown_fields_and_missing_fields_fall_back_to_defaults() {
        let parsed: UpdatePreferences = serde_json::from_str(r#"{"skippedVersion":"3.0.2","extra":1}"#).unwrap();
        assert!(parsed.auto_check);
        assert_eq!(parsed.skipped_version.as_deref(), Some("3.0.2"));
    }
}
