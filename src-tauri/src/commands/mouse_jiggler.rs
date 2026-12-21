//! Mouse Jiggler adapter: Core owns settings, planning and the run loop; this publishes status.

use pctoolkit_core::mouse_jiggler::{
    mouse_jiggler_settings, mouse_jiggler_status, set_mouse_jiggler_settings as save_settings,
    start_mouse_jiggler as start, stop_mouse_jiggler as stop, JigglerLimits, JigglerStatus,
    MouseJigglerSettings, JIGGLER_LIMITS,
};
use pctoolkit_core::CoreError;
use serde::Serialize;
use tauri::AppHandle;

use crate::commands::error::{run_blocking, CommandResult};
use crate::events;

pub const MOUSE_JIGGLER_CHANGED: &str = "mouse-jiggler-changed";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MouseJigglerState {
    pub settings: MouseJigglerSettings,
    pub status: JigglerStatus,
    pub limits: JigglerLimits,
    /// Without elevation, Windows drops the moves while an administrator window is in front.
    pub elevated: bool,
}

fn snapshot() -> MouseJigglerState {
    MouseJigglerState {
        settings: mouse_jiggler_settings(),
        status: mouse_jiggler_status(),
        limits: JIGGLER_LIMITS,
        elevated: pctoolkit_platform::is_user_admin(),
    }
}

#[tauri::command]
pub async fn get_mouse_jiggler_state() -> CommandResult<MouseJigglerState> {
    run_blocking("get_mouse_jiggler_state", || Ok::<_, CoreError>(snapshot())).await
}

#[tauri::command]
pub async fn set_mouse_jiggler_settings(settings: MouseJigglerSettings) -> CommandResult<MouseJigglerState> {
    run_blocking("set_mouse_jiggler_settings", move || {
        save_settings(settings)?;
        Ok::<_, CoreError>(snapshot())
    })
    .await
}

#[tauri::command]
pub async fn start_mouse_jiggler(app: AppHandle) -> CommandResult<MouseJigglerState> {
    run_blocking("start_mouse_jiggler", move || {
        start(move |status| {
            log::info!(
                "mouse_jiggler_status phase={:?} moves={} issue={:?} stop={:?}",
                status.phase,
                status.move_count,
                status.last_issue,
                status.stop_reason
            );
            events::emit(&app, MOUSE_JIGGLER_CHANGED, status.clone());
        })?;
        Ok::<_, CoreError>(snapshot())
    })
    .await
}

#[tauri::command]
pub async fn stop_mouse_jiggler() -> CommandResult<MouseJigglerState> {
    run_blocking("stop_mouse_jiggler", || {
        stop();
        Ok::<_, CoreError>(snapshot())
    })
    .await
}
