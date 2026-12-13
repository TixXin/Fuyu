use serde::{Deserialize, Serialize};

use super::settings::Stored;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) enum AgentStartedAlert {
    EveryTurn,
    NewSession,
    Off,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) enum MessageNoticeStyle {
    Line,
    Banner,
    Panel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) enum GameModeAction {
    Tuck,
    Quiet,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct GameModeApp {
    process: String,
    name: String,
    action: GameModeAction,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct BackgroundSettings {
    agent_alert_completed: bool,
    agent_alert_failed: bool,
    agent_alert_approval: bool,
    agent_alert_question: bool,
    agent_alert_started: AgentStartedAlert,
    agent_alert_seconds: u32,
    agent_remind_seconds: u32,
    agent_quota_alert_percent: u32,
    agent_cost_budget_daily: f64,
    agent_cost_budget_weekly: f64,
    agent_hidden_providers: Vec<String>,
    agent_hooks_auto_install: bool,
    agent_hooks_auto_update: bool,
    agent_keep_awake: bool,
    agent_keep_awake_display: bool,
    calendar_remind_minutes: u32,
    carry_over_incomplete_todos: bool,
    message_notice: MessageNoticeStyle,
    game_do_not_disturb: bool,
    game_mode_apps: Vec<GameModeApp>,
    peripheral_low_battery_alert: bool,
    peripheral_low_battery_threshold: u32,
}

impl Stored for BackgroundSettings {
    const KEY: &'static str = "fuyu-settings";
}

impl Default for BackgroundSettings {
    fn default() -> Self {
        Self {
            agent_alert_completed: true,
            agent_alert_failed: true,
            agent_alert_approval: true,
            agent_alert_question: true,
            agent_alert_started: AgentStartedAlert::Off,
            agent_alert_seconds: 8,
            agent_remind_seconds: 0,
            agent_quota_alert_percent: 80,
            agent_cost_budget_daily: 0.0,
            agent_cost_budget_weekly: 0.0,
            agent_hidden_providers: Vec::new(),
            agent_hooks_auto_install: true,
            agent_hooks_auto_update: true,
            agent_keep_awake: false,
            agent_keep_awake_display: false,
            calendar_remind_minutes: 10,
            carry_over_incomplete_todos: false,
            message_notice: MessageNoticeStyle::Banner,
            game_do_not_disturb: cfg!(not(target_os = "macos")),
            game_mode_apps: Vec::new(),
            peripheral_low_battery_alert: true,
            peripheral_low_battery_threshold: 20,
        }
    }
}

#[plugin_base::host_service("settings.background")]
fn background_settings() -> BackgroundSettings {
    super::settings().read()
}
