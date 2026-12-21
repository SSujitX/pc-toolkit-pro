//! Input Lock adapter: owns the platform hook thread, applies Core settings to it, and reports
//! lock changes to the frontend.
//!
//! The lock is never restored at startup; the app always starts unlocked.

use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};

use pctoolkit_core::history::history_now_ms;
use pctoolkit_core::input_lock::{
    check_shortcut, check_unlock_word, load_input_lock_settings, platform_config, record_lock_session,
    save_input_lock_settings, InputLockSettings, ShortcutCheck, ShortcutSetting, UnlockWordCheck,
};
use pctoolkit_core::CoreError;
use pctoolkit_platform::input_lock::{HotkeyStatus, InputLock, LockChange};
use serde::Serialize;
use tauri::AppHandle;

use crate::commands::error::{run_blocking, CommandResult};
use crate::events;

pub const INPUT_LOCK_CHANGED: &str = "input-lock-changed";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum LockHotkeyState {
    /// The user has not enabled the global lock shortcut.
    Off,
    Registered,
    /// Another program already uses this combination; locking from the page still works.
    Unavailable,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputLockState {
    pub settings: InputLockSettings,
    pub locked: bool,
    pub hotkey: LockHotkeyState,
    /// False when the hook thread could not start (or on a platform without input hooks).
    pub available: bool,
    /// Without elevation, windows that run as administrator keep receiving input.
    pub elevated: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InputLockChanged {
    pub locked: bool,
}

struct Runtime {
    lock: Option<InputLock>,
    settings: Mutex<InputLockSettings>,
    hotkey: Mutex<LockHotkeyState>,
}

static RUNTIME: OnceLock<Runtime> = OnceLock::new();
/// Lock changes travel from the hook thread to the emitter thread, so emitting an event or
/// writing the history record never delays input handling.
static CHANGES: OnceLock<Mutex<Sender<LockChange>>> = OnceLock::new();

fn hotkey_state(status: HotkeyStatus) -> LockHotkeyState {
    match status {
        HotkeyStatus::Off => LockHotkeyState::Off,
        HotkeyStatus::Registered => LockHotkeyState::Registered,
        HotkeyStatus::Unavailable => LockHotkeyState::Unavailable,
    }
}

/// Apply settings to the hook thread and remember the resulting hotkey state.
fn apply(runtime: &Runtime, settings: &InputLockSettings) -> Result<(), CoreError> {
    let Some(lock) = runtime.lock.as_ref() else {
        return Ok(());
    };
    let status = lock.configure(platform_config(settings)?)?;
    *runtime.hotkey.lock().unwrap_or_else(|e| e.into_inner()) = hotkey_state(status);
    Ok(())
}

fn runtime() -> &'static Runtime {
    RUNTIME.get_or_init(|| {
        let settings = load_input_lock_settings();
        let lock = InputLock::start(|change| {
            if let Some(changes) = CHANGES.get() {
                let _ = changes.lock().unwrap_or_else(|e| e.into_inner()).send(change);
            }
        });
        if let Err(error) = &lock {
            log::warn!("input_lock_unavailable error={error}");
        }
        let runtime = Runtime {
            lock: lock.ok(),
            settings: Mutex::new(settings.clone()),
            hotkey: Mutex::new(LockHotkeyState::Off),
        };
        if let Err(error) = apply(&runtime, &settings) {
            log::warn!("input_lock_configure_failed error={error}");
        }
        runtime
    })
}

fn snapshot(runtime: &Runtime) -> InputLockState {
    InputLockState {
        settings: runtime.settings.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        locked: runtime.lock.as_ref().is_some_and(InputLock::is_locked),
        hotkey: *runtime.hotkey.lock().unwrap_or_else(|e| e.into_inner()),
        available: runtime.lock.is_some(),
        elevated: pctoolkit_platform::is_user_admin(),
    }
}

fn unavailable() -> CoreError {
    CoreError::OperationFailed("input lock unavailable".into())
}

/// Start the hook thread (idle until locked) and register the lock shortcut when enabled.
pub fn start_input_lock(app: AppHandle) {
    let (changes_tx, changes_rx) = mpsc::channel::<LockChange>();
    if CHANGES.set(Mutex::new(changes_tx)).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new().name("input-lock-events".into()).spawn(move || {
        // Reads a small settings file and registers a hotkey; kept off the setup path.
        let runtime = runtime();
        let mut locked_at_ms = history_now_ms();
        for change in changes_rx {
            let locked = change == LockChange::Locked;
            log::info!("input_lock_changed locked={locked}");
            events::emit(&app, INPUT_LOCK_CHANGED, InputLockChanged { locked });
            match change {
                LockChange::Locked => locked_at_ms = history_now_ms(),
                LockChange::Unlocked(stats) => {
                    // Settings cannot change while locked, so these are the ones the lock used.
                    let settings = runtime.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
                    record_lock_session(&settings, locked_at_ms, stats);
                }
            }
        }
    });
    if let Err(error) = spawned {
        log::warn!("input_lock_events_thread_failed error={error}");
    }
}

#[tauri::command]
pub async fn get_input_lock_state() -> CommandResult<InputLockState> {
    run_blocking("get_input_lock_state", || Ok::<_, CoreError>(snapshot(runtime()))).await
}

#[tauri::command]
pub async fn check_input_lock_shortcut(shortcut: ShortcutSetting) -> ShortcutCheck {
    check_shortcut(&shortcut)
}

#[tauri::command]
pub async fn check_input_lock_unlock_word(word: String) -> UnlockWordCheck {
    check_unlock_word(&word)
}

#[tauri::command]
pub async fn set_input_lock_settings(settings: InputLockSettings) -> CommandResult<InputLockState> {
    run_blocking("set_input_lock_settings", move || {
        let runtime = runtime();
        // An active lock keeps the shortcut it started with; changing it now could strand it.
        if runtime.lock.as_ref().is_some_and(InputLock::is_locked) {
            return Err(CoreError::OperationBusy);
        }
        let settings = save_input_lock_settings(settings)?;
        *runtime.settings.lock().unwrap_or_else(|e| e.into_inner()) = settings.clone();
        apply(runtime, &settings)?;
        Ok(snapshot(runtime))
    })
    .await
}

#[tauri::command]
pub async fn lock_input() -> CommandResult<InputLockState> {
    run_blocking("lock_input", || {
        let runtime = runtime();
        runtime.lock.as_ref().ok_or_else(unavailable)?.lock()?;
        Ok::<_, CoreError>(snapshot(runtime))
    })
    .await
}

#[tauri::command]
pub async fn unlock_input() -> CommandResult<InputLockState> {
    run_blocking("unlock_input", || {
        let runtime = runtime();
        runtime.lock.as_ref().ok_or_else(unavailable)?.unlock()?;
        Ok::<_, CoreError>(snapshot(runtime))
    })
    .await
}
