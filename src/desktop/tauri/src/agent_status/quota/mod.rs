mod alerts;
mod auto_hooks;
mod format;
mod prefs;
pub(crate) mod runner;
mod runner_eval;
mod runner_io;
mod tide;

pub(super) use auto_hooks::provider_label;
pub(super) use prefs::{
    cc_connect_notice_text, is_away, AgentPushChannel, AgentPushSettings, AgentSoundSettings, AGENT_PUSH_STORAGE_KEY, AGENT_SOUNDS_STORAGE_KEY,
};
pub(super) use runner_io::{send_bark, send_cc_connect, CC_CONNECT_PLUGIN};
pub(crate) use runner::{
    handle_reminder_action, init, opens_on_body_click, reminder_action_label, settings_changed, wake,
};
