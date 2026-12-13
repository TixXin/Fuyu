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
    pub(crate) agent_alert_completed: bool,
    pub(crate) agent_alert_failed: bool,
    pub(crate) agent_alert_approval: bool,
    pub(crate) agent_alert_question: bool,
    pub(crate) agent_alert_started: AgentStartedAlert,
    agent_alert_seconds: u32,
    pub(crate) agent_remind_seconds: u32,
    pub(crate) agent_session_hours: u32,
    pub(crate) agent_quota_alert_percent: u32,
    pub(crate) agent_cost_budget_daily: f64,
    pub(crate) agent_cost_budget_weekly: f64,
    pub(crate) agent_hidden_providers: Vec<String>,
    pub(crate) agent_hooks_auto_install: bool,
    pub(crate) agent_hooks_auto_update: bool,
    pub(crate) agent_keep_awake: bool,
    pub(crate) agent_keep_awake_display: bool,
    pub(crate) calendar_remind_minutes: u32,
    pub(crate) calendar_show_title: bool,
    pub(crate) carry_over_incomplete_todos: bool,
    message_notice: MessageNoticeStyle,
    game_do_not_disturb: bool,
    game_mode_apps: Vec<GameModeApp>,
    peripheral_low_battery_alert: bool,
    peripheral_low_battery_threshold: u32,
    music_enabled: bool,
    lyrics_taskbar: bool,
    pub(crate) island_expand_shortcut: String,
    pub(crate) island_layer_shortcut: String,
    pub(crate) island_layer_shortcut_chosen: bool,
}

fn process_key(process: &str) -> String {
    let lower = process.trim().to_lowercase();
    lower.strip_suffix(".exe").map(str::to_owned).unwrap_or(lower)
}

impl BackgroundSettings {
    pub(crate) fn wants_taskbar_lyrics(&self) -> bool {
        self.music_enabled && self.lyrics_taskbar
    }

    pub(crate) fn quiets(&self, full_screen: bool, process: Option<&str>) -> bool {
        let front = process.map(process_key).filter(|key| !key.is_empty());
        let listed = front.and_then(|front| self.game_mode_apps.iter().find(|app| process_key(&app.process) == front));
        (full_screen && self.game_do_not_disturb) || listed.is_some_and(|app| app.action != GameModeAction::Tuck)
    }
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
            agent_session_hours: 24,
            agent_quota_alert_percent: 80,
            agent_cost_budget_daily: 0.0,
            agent_cost_budget_weekly: 0.0,
            agent_hidden_providers: Vec::new(),
            agent_hooks_auto_install: true,
            agent_hooks_auto_update: true,
            agent_keep_awake: false,
            agent_keep_awake_display: false,
            calendar_remind_minutes: 10,
            calendar_show_title: true,
            carry_over_incomplete_todos: false,
            message_notice: MessageNoticeStyle::Banner,
            game_do_not_disturb: cfg!(not(target_os = "macos")),
            game_mode_apps: Vec::new(),
            peripheral_low_battery_alert: true,
            peripheral_low_battery_threshold: 20,
            music_enabled: true,
            lyrics_taskbar: false,
            island_expand_shortcut: String::new(),
            island_layer_shortcut: String::new(),
            island_layer_shortcut_chosen: false,
        }
    }
}

#[plugin_base::host_service("settings.background")]
fn background_settings() -> BackgroundSettings {
    super::settings().read()
}
