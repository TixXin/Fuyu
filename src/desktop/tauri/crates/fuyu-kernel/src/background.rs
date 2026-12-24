use serde::{Deserialize, Serialize};

use crate::settings::Stored;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum AgentStartedAlert {
    EveryTurn,
    NewSession,
    Off,
    Hidden,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum MessageNoticeStyle {
    Line,
    Banner,
    Panel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum GameModeAction {
    Tuck,
    Quiet,
    Both,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct GameModeApp {
    process: String,
    name: String,
    action: GameModeAction,
    #[serde(default)]
    only_when_filled: bool,
}

impl GameModeApp {
    fn waits_until_filled(&self) -> bool {
        self.only_when_filled && self.action != GameModeAction::Quiet
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
pub struct NotFullscreenApp {
    process: String,
    name: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub enum AgentKeepAwakeScope {
    #[default]
    MobileConnected,
    Always,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct BackgroundSettings {
    pub agent_alert_completed: bool,
    pub agent_alert_failed: bool,
    pub agent_alert_approval: bool,
    pub agent_alert_question: bool,
    pub agent_alert_started: AgentStartedAlert,
    agent_alert_seconds: u32,
    pub agent_remind_seconds: u32,
    pub agent_session_hours: u32,
    pub agent_quota_alert_percent: u32,
    pub agent_cost_budget_daily: f64,
    pub agent_cost_budget_weekly: f64,
    pub agent_hidden_providers: Vec<String>,
    pub agent_orca_sessions: bool,
    pub agent_hooks_auto_install: bool,
    pub agent_hooks_auto_update: bool,
    pub agent_keep_awake: bool,
    pub agent_keep_awake_scope: AgentKeepAwakeScope,
    pub agent_keep_awake_on_battery: bool,
    pub agent_keep_awake_display: bool,
    pub calendar_remind_minutes: u32,
    pub calendar_show_title: bool,
    pub carry_over_incomplete_todos: bool,
    message_notice: MessageNoticeStyle,
    game_do_not_disturb: bool,
    game_mode_apps: Vec<GameModeApp>,
    not_fullscreen_apps: Vec<NotFullscreenApp>,
    peripheral_low_battery_alert: bool,
    peripheral_low_battery_threshold: u32,
    music_enabled: bool,
    lyrics_taskbar: bool,
    pub island_expand_shortcut: String,
    pub island_layer_shortcut: String,
    pub island_layer_shortcut_chosen: bool,
}

pub fn process_key(process: &str) -> String {
    let lower = process.trim().to_lowercase();
    lower.strip_suffix(".exe").map(str::to_owned).unwrap_or(lower)
}

fn listed_key(written: &str) -> String {
    let written = written.trim();
    let path = written.strip_prefix('"').map_or(written, |quoted| quoted.split('"').next().unwrap_or(quoted));
    process_key(path.rsplit(['/', '\\']).next().unwrap_or(path))
}

impl BackgroundSettings {
    pub fn wants_taskbar_lyrics(&self) -> bool {
        self.music_enabled && self.lyrics_taskbar
    }

    pub fn quiets(&self, full_screen: bool, process: Option<&str>, filled: bool) -> bool {
        let front = process.map(process_key).filter(|key| !key.is_empty());
        let listed = front.and_then(|front| self.game_mode_apps.iter().find(|app| listed_key(&app.process) == front));
        (full_screen && self.game_do_not_disturb) || listed.is_some_and(|app| app.action != GameModeAction::Tuck && (filled || !app.waits_until_filled()))
    }

    pub fn not_fullscreen_keys(&self) -> Vec<String> {
        self.not_fullscreen_apps.iter().map(|app| listed_key(&app.process)).filter(|key| !key.is_empty()).collect()
    }

    pub fn tells_filled_windows_apart(&self) -> bool {
        self.game_mode_apps.iter().any(|app| app.action != GameModeAction::Quiet)
    }

    pub fn needs_quiet_watch(&self) -> bool {
        self.game_do_not_disturb || self.game_mode_apps.iter().any(|app| app.action != GameModeAction::Tuck)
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
            agent_orca_sessions: true,
            agent_hooks_auto_install: true,
            agent_hooks_auto_update: true,
            agent_keep_awake: true,
            agent_keep_awake_scope: AgentKeepAwakeScope::MobileConnected,
            agent_keep_awake_on_battery: false,
            agent_keep_awake_display: false,
            calendar_remind_minutes: 10,
            calendar_show_title: true,
            carry_over_incomplete_todos: false,
            message_notice: MessageNoticeStyle::Banner,
            game_do_not_disturb: cfg!(not(target_os = "macos")),
            game_mode_apps: Vec::new(),
            not_fullscreen_apps: Vec::new(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn needs_quiet_watch_only_when_fullscreen_dnd_or_quiet_app_is_configured() {
        let mut settings = BackgroundSettings { game_do_not_disturb: false, game_mode_apps: Vec::new(), ..Default::default() };
        assert!(!settings.needs_quiet_watch());

        settings.game_mode_apps.push(GameModeApp {
            process: "game.exe".into(),
            name: "Game".into(),
            action: GameModeAction::Tuck,
            only_when_filled: false,
        });
        assert!(!settings.needs_quiet_watch());

        settings.game_mode_apps[0].action = GameModeAction::Quiet;
        assert!(settings.needs_quiet_watch());

        settings.game_mode_apps[0].action = GameModeAction::Both;
        assert!(settings.needs_quiet_watch());

        settings.game_mode_apps.clear();
        settings.game_do_not_disturb = true;
        assert!(settings.needs_quiet_watch());
    }
}
