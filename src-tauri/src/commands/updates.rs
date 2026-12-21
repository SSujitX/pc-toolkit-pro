//! Background update discovery over the Tauri updater plugin.
//!
//! A Rust thread (not a webview timer, which WebView2 throttles while the window sits hidden in
//! the tray) checks the signed `latest.json` shortly after launch and then on the Core schedule.
//! It only *announces* a newer build; downloading and installing stay user actions in the About
//! dialog, which acquires its own updater handle through the frontend plugin API.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pctoolkit_core::app_update::{
    load_update_preferences, save_update_preferences, should_announce, UpdateCheckSchedule,
    UpdatePreferences,
};
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

use crate::events;

pub const APP_UPDATE_AVAILABLE: &str = "app-update-available";

const TICK: Duration = Duration::from_secs(15);
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);

/// What the last automatic check found. `revision` lets the frontend ignore stale copies when the
/// event and the initial `get_app_update_notice` read race each other.
#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AppUpdateNotice {
    pub revision: u64,
    /// Newer signed version to announce; `None` when up to date, skipped, or not checked yet.
    pub version: Option<String>,
}

static NOTICE: Mutex<AppUpdateNotice> = Mutex::new(AppUpdateNotice { revision: 0, version: None });
static PREFERENCES: Mutex<Option<UpdatePreferences>> = Mutex::new(None);
/// Set when automatic checks are switched back on, so the thread checks soon.
static CHECK_SOON: AtomicBool = AtomicBool::new(false);

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn current_preferences() -> UpdatePreferences {
    let mut cached = PREFERENCES.lock().unwrap_or_else(|e| e.into_inner());
    cached.get_or_insert_with(load_update_preferences).clone()
}

/// Replace the announced version; emits only when it actually changes.
fn publish(app: &AppHandle, version: Option<String>) {
    let notice = {
        let mut notice = NOTICE.lock().unwrap_or_else(|e| e.into_inner());
        if notice.version == version {
            return;
        }
        notice.revision += 1;
        notice.version = version;
        notice.clone()
    };
    events::emit(app, APP_UPDATE_AVAILABLE, notice);
}

async fn check_once(app: &AppHandle) -> Result<Option<String>, String> {
    let updater = app
        .updater_builder()
        .timeout(CHECK_TIMEOUT)
        .build()
        .map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?;
    Ok(update.map(|u| u.version))
}

pub fn start_update_check_scheduler(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("app-update-check".into())
        .spawn(move || {
            let mut schedule = UpdateCheckSchedule::new(now_ms());
            loop {
                std::thread::sleep(TICK);
                let preferences = current_preferences();
                if !preferences.auto_check {
                    CHECK_SOON.store(false, Ordering::Relaxed);
                    continue;
                }
                let now = now_ms();
                if CHECK_SOON.swap(false, Ordering::Relaxed) {
                    schedule.request_soon(now);
                }
                if !schedule.is_due(now) {
                    continue;
                }
                match tauri::async_runtime::block_on(check_once(&app)) {
                    Ok(found) => {
                        schedule.record_success(now_ms());
                        // Re-read: the user may have skipped this version while the request ran.
                        let preferences = current_preferences();
                        let announce = found.filter(|v| should_announce(v, &preferences));
                        if let Some(version) = &announce {
                            log::info!("app_update_available version={version}");
                        }
                        publish(&app, announce);
                    }
                    Err(error) => {
                        schedule.record_failure(now_ms());
                        log::warn!("app_update_check_failed error={error}");
                    }
                }
            }
        });
    if let Err(error) = spawned {
        log::error!("app_update_check_thread_failed error={error}");
    }
}

#[tauri::command]
pub fn get_app_update_notice() -> AppUpdateNotice {
    NOTICE.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command]
pub async fn get_update_preferences() -> Result<UpdatePreferences, String> {
    tauri::async_runtime::spawn_blocking(current_preferences)
        .await
        .map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn set_update_preferences(
    app: AppHandle,
    preferences: UpdatePreferences,
) -> Result<UpdatePreferences, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let previous = current_preferences();
        let saved = save_update_preferences(preferences).map_err(|e| e.to_string())?;
        *PREFERENCES.lock().unwrap_or_else(|e| e.into_inner()) = Some(saved.clone());
        if saved.auto_check && !previous.auto_check {
            CHECK_SOON.store(true, Ordering::Relaxed);
        }
        // Skipping (or turning off checks) withdraws the current announcement.
        let announced = NOTICE.lock().unwrap_or_else(|e| e.into_inner()).version.clone();
        if let Some(version) = announced {
            if !saved.auto_check || !should_announce(&version, &saved) {
                publish(&app, None);
            }
        }
        Ok(saved)
    })
    .await
    .map_err(|e| e.to_string())?
}
