use pctoolkit_platform::{
    cancel_scheduled_shutdown as platform_cancel, execute_power_action,
    schedule_shutdown as platform_schedule,
};
use serde::{Deserialize, Serialize};

use crate::history::{append_history, history_now_ms, session_length_text, HistoryOutcome, HistoryWrite};
use crate::shared::CoreResult;

pub use pctoolkit_platform::PowerAction;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ScheduleRequest {
    pub seconds: u64,
}

fn action_text(action: PowerAction) -> &'static str {
    match action {
        PowerAction::Shutdown => "Shut down",
        PowerAction::Restart => "Restarted",
        PowerAction::Sleep => "Put the PC to sleep",
        PowerAction::Hibernate => "Hibernated",
        PowerAction::Lock => "Locked Windows",
        PowerAction::SignOut => "Signed out",
    }
}

pub fn execute_power(action: PowerAction) -> CoreResult<()> {
    let started = history_now_ms();
    execute_power_action(action)?;
    append_history(HistoryWrite {
        category: "power".into(),
        title_key: "history.titles.power".into(),
        summary: action_text(action).into(),
        started_at_ms: started,
        finished_at_ms: history_now_ms(),
        outcome: HistoryOutcome::Completed,
        planned_bytes: None,
        result_bytes: None,
        selected_item_count: 1,
        affected_item_count: 1,
        failed_item_count: 0,
        detail_lines: Vec::new(),
        action: format!("{action:?}"),
        detail: None,
    });
    Ok(())
}

pub fn schedule_shutdown(request: ScheduleRequest) -> CoreResult<()> {
    if request.seconds == 0 || request.seconds > 86400 {
        return Err(crate::CoreError::InvalidInput(
            "seconds must be 1..=86400".into(),
        ));
    }
    let started = history_now_ms();
    platform_schedule(request.seconds)?;
    append_history(HistoryWrite {
        category: "power".into(),
        title_key: "history.titles.scheduleShutdown".into(),
        summary: format!("Set to shut down after {}", session_length_text(0, request.seconds as i64 * 1000)),
        started_at_ms: started,
        finished_at_ms: history_now_ms(),
        outcome: HistoryOutcome::Completed,
        planned_bytes: None,
        result_bytes: None,
        selected_item_count: 1,
        affected_item_count: 1,
        failed_item_count: 0,
        detail_lines: Vec::new(),
        action: format!("schedule_shutdown_{}", request.seconds),
        detail: Some(format!("seconds={}", request.seconds)),
    });
    Ok(())
}

pub fn cancel_scheduled_shutdown() -> CoreResult<()> {
    let started = history_now_ms();
    platform_cancel()?;
    append_history(HistoryWrite {
        category: "power".into(),
        title_key: "history.titles.cancelSchedule".into(),
        summary: "Windows will not shut down by itself".into(),
        started_at_ms: started,
        finished_at_ms: history_now_ms(),
        outcome: HistoryOutcome::Completed,
        planned_bytes: None,
        result_bytes: None,
        selected_item_count: 1,
        affected_item_count: 1,
        failed_item_count: 0,
        detail_lines: Vec::new(),
        action: "cancel_scheduled_shutdown".into(),
        detail: None,
    });
    Ok(())
}
