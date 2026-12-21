//! Input Lock: temporarily block the keyboard and / or mouse until a shortcut is pressed.
//!
//! Core owns the settings file and the shortcut policy; the hooks themselves live in
//! `pctoolkit_platform::input_lock`. Settings are persisted in
//! `%LOCALAPPDATA%\PC Toolkit Pro\input-lock.json` (unreadable or invalid → defaults). The lock
//! state is never persisted: the app always starts unlocked, so a restart is a way back in.

use pctoolkit_platform::input_lock::{
    InputLockConfig, LockShortcut, LockStats, UnlockWord, UNLOCK_WORD_MAX_KEYS,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

use crate::history::{append_history, history_now_ms, session_length_text, HistoryOutcome, HistoryWrite};
use crate::shared::{CoreError, CoreResult};

/// A shortcut as the frontend records it. `key` is a `KeyboardEvent.code` value
/// (`KeyA`–`KeyZ`, `Digit0`–`Digit9`, `F1`–`F12`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ShortcutSetting {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: String,
}

impl Default for ShortcutSetting {
    fn default() -> Self {
        Self { ctrl: true, alt: true, shift: true, key: "KeyL".into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct InputLockSettings {
    /// Pressing the shortcut anywhere locks. Off by default so the app claims no global hotkey
    /// until the user asks for it. Unlocking with the shortcut works either way.
    pub hotkey_enabled: bool,
    pub shortcut: ShortcutSetting,
    /// Optional word (lower-case letters and digits) that also unlocks when typed while locked.
    /// Empty = off. Stored as plain text: this is a convenience lock, not a credential.
    pub unlock_word: String,
    /// Typing the word in any program locks as well. Only matters once a word is set, so nothing
    /// listens to the keyboard while unlocked before the user has chosen one.
    pub lock_with_word: bool,
    pub block_keyboard: bool,
    /// Every button (left, right, middle, side buttons) and the wheel.
    pub block_mouse_buttons: bool,
    /// Freeze the pointer as well. Off by default: the pointer keeps moving, so the screen
    /// visibly stays alive, while clicks and scrolling do nothing. Test builds stored this as
    /// `blockMouseMove` with the opposite default; that name is ignored on purpose, so nobody
    /// keeps a frozen pointer they never asked for.
    pub freeze_pointer: bool,
}

impl Default for InputLockSettings {
    fn default() -> Self {
        Self {
            hotkey_enabled: false,
            shortcut: ShortcutSetting::default(),
            unlock_word: String::new(),
            lock_with_word: true,
            block_keyboard: true,
            block_mouse_buttons: true,
            freeze_pointer: false,
        }
    }
}

/// Result of checking a recorded shortcut.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShortcutCheck {
    Ok,
    /// Only letters, digits and F1–F12 can be the main key.
    UnsupportedKey,
    /// Too easy to press by accident, or it would take an everyday combination away from every
    /// other program.
    NeedsModifiers,
    /// Windows or most programs rely on this combination.
    Reserved,
}

/// Result of checking an unlock word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum UnlockWordCheck {
    /// Usable, or empty (no unlock word).
    Ok,
    TooShort,
    TooLong,
    /// Only the letters a–z and digits can be matched key by key on every keyboard layout.
    UnsupportedCharacter,
}

/// Shorter words are too easy to hit by accident (a child or a pet on the keyboard).
pub const UNLOCK_WORD_MIN_CHARS: usize = 4;

/// The form a word is stored and compared in: trimmed, lower case.
pub fn normalize_unlock_word(word: &str) -> String {
    word.trim().to_ascii_lowercase()
}

/// Pure policy for an unlock word, applied to its normalized form.
pub fn check_unlock_word(word: &str) -> UnlockWordCheck {
    let word = normalize_unlock_word(word);
    if word.is_empty() {
        return UnlockWordCheck::Ok;
    }
    if !word.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit()) {
        return UnlockWordCheck::UnsupportedCharacter;
    }
    match word.len() {
        n if n < UNLOCK_WORD_MIN_CHARS => UnlockWordCheck::TooShort,
        n if n > UNLOCK_WORD_MAX_KEYS => UnlockWordCheck::TooLong,
        _ => UnlockWordCheck::Ok,
    }
}

/// Why settings were rejected (carried as the `InvalidInput` detail; the UI checks before saving).
const REASON_SHORTCUT: &str = "input lock shortcut";
const REASON_UNLOCK_WORD: &str = "input lock unlock word";
const REASON_NOTHING_BLOCKED: &str = "input lock blocks nothing";

fn is_function_key(key: &str) -> bool {
    key.starts_with('F') && key.len() >= 2
}

/// Virtual-key code for a supported `KeyboardEvent.code`.
pub fn shortcut_virtual_key(key: &str) -> Option<u32> {
    if let Some(letter) = key.strip_prefix("Key") {
        let mut chars = letter.chars();
        return match (chars.next(), chars.next()) {
            (Some(c @ 'A'..='Z'), None) => Some(c as u32),
            _ => None,
        };
    }
    if let Some(digit) = key.strip_prefix("Digit") {
        let mut chars = digit.chars();
        return match (chars.next(), chars.next()) {
            (Some(c @ '0'..='9'), None) => Some(c as u32),
            _ => None,
        };
    }
    let number = key.strip_prefix('F')?;
    // Reject forms such as `F01` or `F+1` that `parse` would accept.
    if number.is_empty() || number.starts_with('0') || !number.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    match number.parse::<u32>().ok()? {
        n @ 1..=12 => Some(0x70 + n - 1),
        _ => None,
    }
}

/// Pure policy for an acceptable lock / unlock shortcut.
///
/// Letters and digits need two modifiers; a function key needs Ctrl or Alt (alone or with more).
pub fn check_shortcut(shortcut: &ShortcutSetting) -> ShortcutCheck {
    if shortcut_virtual_key(&shortcut.key).is_none() {
        return ShortcutCheck::UnsupportedKey;
    }
    let modifiers = [shortcut.ctrl, shortcut.alt, shortcut.shift].iter().filter(|held| **held).count();
    if is_function_key(&shortcut.key) {
        if !(shortcut.ctrl || shortcut.alt) {
            return ShortcutCheck::NeedsModifiers;
        }
        // Alt+F4 closes windows and Ctrl+F4 closes tabs.
        if shortcut.key == "F4" && modifiers == 1 {
            return ShortcutCheck::Reserved;
        }
        return ShortcutCheck::Ok;
    }
    if modifiers < 2 {
        return ShortcutCheck::NeedsModifiers;
    }
    ShortcutCheck::Ok
}

pub fn validate_settings(settings: &InputLockSettings) -> CoreResult<()> {
    if check_shortcut(&settings.shortcut) != ShortcutCheck::Ok {
        return Err(CoreError::InvalidInput(REASON_SHORTCUT.into()));
    }
    // Stored words are always normalized, so a different spelling means a hand-edited file.
    if check_unlock_word(&settings.unlock_word) != UnlockWordCheck::Ok
        || settings.unlock_word != normalize_unlock_word(&settings.unlock_word)
    {
        return Err(CoreError::InvalidInput(REASON_UNLOCK_WORD.into()));
    }
    if !(settings.block_keyboard || settings.block_mouse_buttons || settings.freeze_pointer) {
        return Err(CoreError::InvalidInput(REASON_NOTHING_BLOCKED.into()));
    }
    Ok(())
}

/// Platform configuration for valid settings.
pub fn platform_config(settings: &InputLockSettings) -> CoreResult<InputLockConfig> {
    validate_settings(settings)?;
    let vk = shortcut_virtual_key(&settings.shortcut.key)
        .ok_or_else(|| CoreError::InvalidInput(REASON_SHORTCUT.into()))?;
    // Letters match by their upper-case virtual-key code; digits are their own code.
    let word_keys: Vec<u32> = settings.unlock_word.bytes().map(|b| u32::from(b.to_ascii_uppercase())).collect();
    Ok(InputLockConfig {
        unlock_word: UnlockWord::new(&word_keys),
        lock_with_word: settings.lock_with_word,
        shortcut: LockShortcut {
            ctrl: settings.shortcut.ctrl,
            alt: settings.shortcut.alt,
            shift: settings.shortcut.shift,
            vk,
        },
        hotkey_enabled: settings.hotkey_enabled,
        block_keyboard: settings.block_keyboard,
        block_mouse_buttons: settings.block_mouse_buttons,
        freeze_pointer: settings.freeze_pointer,
    })
}

fn settings_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("APPDATA"))?;
    Some(PathBuf::from(base).join("PC Toolkit Pro").join("input-lock.json"))
}

fn parse_settings(raw: &str) -> InputLockSettings {
    serde_json::from_str::<InputLockSettings>(raw)
        .ok()
        // A hand-edited file must never leave the lock without a usable way out.
        .filter(|settings| validate_settings(settings).is_ok())
        .unwrap_or_default()
}

pub fn load_input_lock_settings() -> InputLockSettings {
    settings_path()
        .and_then(|path| fs::read_to_string(path).ok())
        .map(|raw| parse_settings(&raw))
        .unwrap_or_default()
}

pub fn save_input_lock_settings(mut settings: InputLockSettings) -> CoreResult<InputLockSettings> {
    settings.unlock_word = normalize_unlock_word(&settings.unlock_word);
    validate_settings(&settings)?;
    let path = settings_path().ok_or_else(|| CoreError::OperationFailed("settings path".into()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    }
    let raw = serde_json::to_string_pretty(&settings).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    fs::write(path, raw).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    Ok(settings)
}

fn lock_session_record(
    settings: &InputLockSettings,
    started_at_ms: i64,
    finished_at_ms: i64,
    stats: LockStats,
) -> HistoryWrite {
    let mut targets = Vec::new();
    let mut detail_lines = Vec::new();
    if settings.block_keyboard {
        targets.push("keyboard");
        detail_lines.push(format!("Key presses blocked: {}", stats.blocked_keys));
    }
    if settings.block_mouse_buttons {
        targets.push("mouse buttons and wheel");
        detail_lines.push(format!("Clicks blocked: {}", stats.blocked_clicks));
        detail_lines.push(format!("Scroll steps blocked: {}", stats.blocked_scrolls));
    }
    if settings.freeze_pointer {
        targets.push("mouse movement");
    }
    detail_lines.insert(0, format!("Locked: {}", targets.join(", ")));
    let blocked = stats
        .blocked_keys
        .saturating_add(stats.blocked_clicks)
        .saturating_add(stats.blocked_scrolls);
    HistoryWrite {
        category: "inputLock".into(),
        title_key: "history.titles.inputLock".into(),
        summary: format!(
            "Locked for {}, {blocked} blocked",
            session_length_text(started_at_ms, finished_at_ms)
        ),
        started_at_ms,
        finished_at_ms,
        outcome: HistoryOutcome::Completed,
        planned_bytes: None,
        result_bytes: None,
        selected_item_count: 0,
        affected_item_count: 0,
        failed_item_count: 0,
        detail_lines,
        action: "input_lock_session".into(),
        detail: None,
    }
}

/// Adds one Activity History record for a lock that just ended: what was locked, for how long
/// and how much input it held back. Counts only; the keys themselves are never recorded.
pub fn record_lock_session(settings: &InputLockSettings, started_at_ms: i64, stats: LockStats) {
    append_history(lock_session_record(settings, started_at_ms, history_now_ms(), stats));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(ctrl: bool, alt: bool, shift: bool, key: &str) -> ShortcutSetting {
        ShortcutSetting { ctrl, alt, shift, key: key.into() }
    }

    #[test]
    fn maps_supported_keys_to_virtual_keys() {
        assert_eq!(shortcut_virtual_key("KeyA"), Some(0x41));
        assert_eq!(shortcut_virtual_key("KeyZ"), Some(0x5A));
        assert_eq!(shortcut_virtual_key("Digit0"), Some(0x30));
        assert_eq!(shortcut_virtual_key("Digit9"), Some(0x39));
        assert_eq!(shortcut_virtual_key("F1"), Some(0x70));
        assert_eq!(shortcut_virtual_key("F12"), Some(0x7B));
    }

    #[test]
    fn rejects_unsupported_keys() {
        for key in ["", "Key", "Keya", "KeyAB", "Digit", "Digit10", "F", "F0", "F01", "F13", "F+1", "Escape", "Delete", "Space"] {
            assert_eq!(shortcut_virtual_key(key), None, "{key}");
            assert_eq!(check_shortcut(&shortcut(true, true, true, key)), ShortcutCheck::UnsupportedKey, "{key}");
        }
    }

    #[test]
    fn letters_and_digits_need_two_modifiers() {
        assert_eq!(check_shortcut(&shortcut(true, false, false, "KeyC")), ShortcutCheck::NeedsModifiers);
        assert_eq!(check_shortcut(&shortcut(false, false, false, "Digit1")), ShortcutCheck::NeedsModifiers);
        assert_eq!(check_shortcut(&shortcut(true, false, true, "KeyK")), ShortcutCheck::Ok);
        assert_eq!(check_shortcut(&shortcut(true, true, false, "Digit1")), ShortcutCheck::Ok);
        assert_eq!(check_shortcut(&shortcut(false, true, true, "KeyK")), ShortcutCheck::Ok);
    }

    #[test]
    fn function_keys_need_ctrl_or_alt_and_never_take_close_shortcuts() {
        assert_eq!(check_shortcut(&shortcut(false, false, false, "F9")), ShortcutCheck::NeedsModifiers);
        assert_eq!(check_shortcut(&shortcut(false, false, true, "F9")), ShortcutCheck::NeedsModifiers);
        assert_eq!(check_shortcut(&shortcut(true, false, false, "F9")), ShortcutCheck::Ok);
        assert_eq!(check_shortcut(&shortcut(false, true, false, "F4")), ShortcutCheck::Reserved);
        assert_eq!(check_shortcut(&shortcut(true, false, false, "F4")), ShortcutCheck::Reserved);
        assert_eq!(check_shortcut(&shortcut(true, true, false, "F4")), ShortcutCheck::Ok);
    }

    #[test]
    fn defaults_are_valid_and_leave_only_the_pointer_moving() {
        let settings = InputLockSettings::default();
        assert!(validate_settings(&settings).is_ok());
        assert!(!settings.hotkey_enabled);
        let config = platform_config(&settings).unwrap();
        assert!(config.block_keyboard && config.block_mouse_buttons);
        assert!(!config.freeze_pointer, "the pointer keeps moving unless the user freezes it");
        assert_eq!(config.shortcut, LockShortcut { ctrl: true, alt: true, shift: true, vk: 0x4C });
    }

    #[test]
    fn settings_that_block_nothing_are_rejected() {
        let settings = InputLockSettings {
            block_keyboard: false,
            block_mouse_buttons: false,
            freeze_pointer: false,
            ..InputLockSettings::default()
        };
        assert!(matches!(validate_settings(&settings), Err(CoreError::InvalidInput(_))));
        assert!(platform_config(&settings).is_err());
    }

    #[test]
    fn unreadable_or_unsafe_files_fall_back_to_defaults() {
        assert_eq!(parse_settings("not json"), InputLockSettings::default());
        // A shortcut that could not be typed back would leave no way to unlock.
        let unsafe_shortcut = r#"{"shortcut":{"ctrl":false,"alt":false,"shift":false,"key":"KeyA"}}"#;
        assert_eq!(parse_settings(unsafe_shortcut), InputLockSettings::default());
        let nothing = r#"{"blockKeyboard":false,"blockMouseButtons":false,"freezePointer":false}"#;
        assert_eq!(parse_settings(nothing), InputLockSettings::default());
    }

    #[test]
    fn unlock_words_are_letters_and_digits_of_a_sensible_length() {
        assert_eq!(check_unlock_word(""), UnlockWordCheck::Ok);
        assert_eq!(check_unlock_word("   "), UnlockWordCheck::Ok);
        assert_eq!(check_unlock_word("yyyy"), UnlockWordCheck::Ok);
        assert_eq!(check_unlock_word("  Open5ESAME "), UnlockWordCheck::Ok);
        assert_eq!(check_unlock_word("yyy"), UnlockWordCheck::TooShort);
        assert_eq!(check_unlock_word(&"a".repeat(UNLOCK_WORD_MAX_KEYS)), UnlockWordCheck::Ok);
        assert_eq!(check_unlock_word(&"a".repeat(UNLOCK_WORD_MAX_KEYS + 1)), UnlockWordCheck::TooLong);
        for word in ["two words", "pass-word", "naïve", "abc!", "пароль"] {
            assert_eq!(check_unlock_word(word), UnlockWordCheck::UnsupportedCharacter, "{word}");
        }
        assert_eq!(normalize_unlock_word("  Open5ESAME "), "open5esame");
    }

    #[test]
    fn the_unlock_word_reaches_the_platform_as_key_codes() {
        let settings = InputLockSettings { unlock_word: "ab9".repeat(2), ..InputLockSettings::default() };
        let config = platform_config(&settings).unwrap();
        assert_eq!(config.unlock_word, UnlockWord::new(&[0x41, 0x42, 0x39, 0x41, 0x42, 0x39]));
        assert_eq!(platform_config(&InputLockSettings::default()).unwrap().unlock_word, None);
    }

    #[test]
    fn invalid_or_unnormalized_words_are_rejected() {
        for word in ["abc", "has space", "UPPER"] {
            let settings = InputLockSettings { unlock_word: word.into(), ..InputLockSettings::default() };
            assert!(matches!(validate_settings(&settings), Err(CoreError::InvalidInput(_))), "{word}");
        }
        assert_eq!(parse_settings(r#"{"unlockWord":"ab"}"#), InputLockSettings::default());
        assert_eq!(parse_settings(r#"{"unlockWord":"yyyy"}"#).unlock_word, "yyyy");
    }

    #[test]
    fn partial_files_keep_the_remaining_defaults() {
        let parsed = parse_settings(r#"{"hotkeyEnabled":true,"freezePointer":true}"#);
        assert!(parsed.hotkey_enabled && parsed.block_keyboard && parsed.block_mouse_buttons);
        assert!(parsed.freeze_pointer);
        assert_eq!(parsed.shortcut, ShortcutSetting::default());
    }

    #[test]
    fn a_pointer_frozen_by_a_test_build_moves_again() {
        let stored = r#"{"hotkeyEnabled":true,"unlockWord":"yyyy","blockKeyboard":true,"blockMouseButtons":true,"blockMouseMove":true}"#;
        let parsed = parse_settings(stored);
        assert!(!parsed.freeze_pointer);
        assert_eq!(parsed.unlock_word, "yyyy", "the rest of the file still counts");
        assert!(parsed.lock_with_word, "a word set before this option existed locks as well");
    }

    #[test]
    fn a_lock_session_is_recorded_with_counts_only() {
        let stats = LockStats { blocked_keys: 12, blocked_clicks: 3, blocked_scrolls: 5 };
        let record = lock_session_record(&InputLockSettings::default(), 1_000, 126_000, stats);
        assert_eq!(record.category, "inputLock");
        assert_eq!(record.summary, "Locked for 2 min 5 sec, 20 blocked");
        assert_eq!(
            record.detail_lines,
            [
                "Locked: keyboard, mouse buttons and wheel",
                "Key presses blocked: 12",
                "Clicks blocked: 3",
                "Scroll steps blocked: 5",
            ]
        );

        let mouse_only = InputLockSettings {
            block_keyboard: false,
            freeze_pointer: true,
            unlock_word: "yyyy".into(),
            ..InputLockSettings::default()
        };
        let record = lock_session_record(&mouse_only, 0, 9_000, LockStats::default());
        assert_eq!(record.detail_lines[0], "Locked: mouse buttons and wheel, mouse movement");
        assert_eq!(record.detail_lines.len(), 3, "no key count for a lock that left the keyboard alone");
        let text = format!("{} {}", record.summary, record.detail_lines.join(" "));
        assert!(!text.contains("yyyy"), "the unlock word never reaches history");
    }
}
