//! Input Lock: temporarily block the keyboard and / or mouse until a shortcut is pressed.
//!
//! Core owns the settings file and the shortcut policy; the hooks themselves live in
//! `pctoolkit_platform::input_lock`. Settings are persisted in
//! `%LOCALAPPDATA%\PC Toolkit Pro\input-lock.json` (unreadable or invalid → defaults). The lock
//! state is never persisted: the app always starts unlocked, so a restart is a way back in.

use pctoolkit_platform::input_lock::{InputLockConfig, LockShortcut};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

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
    pub block_keyboard: bool,
    /// Buttons and wheel.
    pub block_mouse_buttons: bool,
    pub block_mouse_move: bool,
}

impl Default for InputLockSettings {
    fn default() -> Self {
        Self {
            hotkey_enabled: false,
            shortcut: ShortcutSetting::default(),
            block_keyboard: true,
            block_mouse_buttons: true,
            block_mouse_move: true,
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

/// Why settings were rejected (carried as the `InvalidInput` detail; the UI checks before saving).
const REASON_SHORTCUT: &str = "input lock shortcut";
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
    if !(settings.block_keyboard || settings.block_mouse_buttons || settings.block_mouse_move) {
        return Err(CoreError::InvalidInput(REASON_NOTHING_BLOCKED.into()));
    }
    Ok(())
}

/// Platform configuration for valid settings.
pub fn platform_config(settings: &InputLockSettings) -> CoreResult<InputLockConfig> {
    validate_settings(settings)?;
    let vk = shortcut_virtual_key(&settings.shortcut.key)
        .ok_or_else(|| CoreError::InvalidInput(REASON_SHORTCUT.into()))?;
    Ok(InputLockConfig {
        shortcut: LockShortcut {
            ctrl: settings.shortcut.ctrl,
            alt: settings.shortcut.alt,
            shift: settings.shortcut.shift,
            vk,
        },
        hotkey_enabled: settings.hotkey_enabled,
        block_keyboard: settings.block_keyboard,
        block_mouse_buttons: settings.block_mouse_buttons,
        block_mouse_move: settings.block_mouse_move,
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

pub fn save_input_lock_settings(settings: InputLockSettings) -> CoreResult<InputLockSettings> {
    validate_settings(&settings)?;
    let path = settings_path().ok_or_else(|| CoreError::OperationFailed("settings path".into()))?;
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    }
    let raw = serde_json::to_string_pretty(&settings).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    fs::write(path, raw).map_err(|e| CoreError::OperationFailed(e.to_string()))?;
    Ok(settings)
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
    fn defaults_are_valid_and_lock_everything() {
        let settings = InputLockSettings::default();
        assert!(validate_settings(&settings).is_ok());
        assert!(!settings.hotkey_enabled);
        let config = platform_config(&settings).unwrap();
        assert!(config.block_keyboard && config.block_mouse_buttons && config.block_mouse_move);
        assert_eq!(config.shortcut, LockShortcut { ctrl: true, alt: true, shift: true, vk: 0x4C });
    }

    #[test]
    fn settings_that_block_nothing_are_rejected() {
        let settings = InputLockSettings {
            block_keyboard: false,
            block_mouse_buttons: false,
            block_mouse_move: false,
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
        let nothing = r#"{"blockKeyboard":false,"blockMouseButtons":false,"blockMouseMove":false}"#;
        assert_eq!(parse_settings(nothing), InputLockSettings::default());
    }

    #[test]
    fn partial_files_keep_the_remaining_defaults() {
        let parsed = parse_settings(r#"{"hotkeyEnabled":true,"blockMouseMove":false}"#);
        assert!(parsed.hotkey_enabled && parsed.block_keyboard && parsed.block_mouse_buttons);
        assert!(!parsed.block_mouse_move);
        assert_eq!(parsed.shortcut, ShortcutSetting::default());
    }
}
