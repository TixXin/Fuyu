mod alerts;
mod auto_hooks;
mod format;
mod prefs;
pub(crate) mod runner;
mod runner_eval;
mod runner_io;
mod tide;

pub(crate) use runner::{
    handle_reminder_action, init, opens_on_body_click, reminder_action_label, settings_changed, wake,
};
