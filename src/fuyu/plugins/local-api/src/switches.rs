use std::collections::BTreeSet;

use fuyu_contracts_plugins::commands::Plugin as InstalledPlugin;

use crate::routes::ApiError;

pub const TODOS_PLUGIN: &str = "@fuyu/todos";
pub const NOTES_PLUGIN: &str = "@fuyu/notes";
pub const CLIPBOARD_PLUGIN: &str = "@fuyu/clipboard-history";
pub const AGENTS_PLUGIN: &str = "@fuyu/agents";
pub const MESSAGES_PLUGIN: &str = "@fuyu/messages";

const FEATURES: &[(&str, &str, &str)] = &[
    ("todos.", TODOS_PLUGIN, "Todos are switched off in Fuyu."),
    ("note.", NOTES_PLUGIN, "Daily notes are switched off in Fuyu."),
    ("agentStatus.", AGENTS_PLUGIN, "AI Agent is switched off in Fuyu."),
    (
        "clipboard.change",
        AGENTS_PLUGIN,
        "AI Agent is switched off in Fuyu, so nobody can be asked to allow clipboard changes.",
    ),
    ("clipboard.", CLIPBOARD_PLUGIN, "The clipboard is switched off in Fuyu."),
    ("notify", MESSAGES_PLUGIN, "Messages are switched off in Fuyu."),
    ("activities.", MESSAGES_PLUGIN, "Messages are switched off in Fuyu."),
    (
        "ask",
        AGENTS_PLUGIN,
        "AI Agent is switched off in Fuyu, so questions have nowhere to show.",
    ),
];

#[derive(Debug, Clone, Default)]
pub struct FeatureRoster {
    pub loaded: bool,
    pub active: BTreeSet<String>,
}

impl FeatureRoster {
    pub fn update(&mut self, plugins: &[InstalledPlugin]) {
        if plugins.is_empty() {
            self.loaded = false;
            self.active.clear();
            return;
        }
        self.loaded = true;
        self.active = plugins
            .iter()
            .filter(|plugin| plugin.on)
            .map(|plugin| normalize_plugin_id(&plugin.id))
            .collect();
    }

    pub fn is_on(&self, plugin: &str) -> bool {
        if !self.loaded {
            return true;
        }
        self.active.contains(&normalize_plugin_id(plugin))
    }

    pub fn check(&self, method: &str) -> Result<(), ApiError> {
        check_with(method, |plugin| self.is_on(plugin))
    }
}

fn normalize_plugin_id(id: &str) -> String {
    match id {
        "todos" => TODOS_PLUGIN.to_owned(),
        "notes" => NOTES_PLUGIN.to_owned(),
        "clipboard" | "clipboard-history" => CLIPBOARD_PLUGIN.to_owned(),
        "agents" => AGENTS_PLUGIN.to_owned(),
        "messages" => MESSAGES_PLUGIN.to_owned(),
        other => other.to_owned(),
    }
}

pub fn check_with(method: &str, mut enabled: impl FnMut(&str) -> bool) -> Result<(), ApiError> {
    for &(prefix, plugin, message) in FEATURES {
        if method.starts_with(prefix) && !enabled(&normalize_plugin_id(plugin)) {
            return Err(ApiError::new(503, message));
        }
    }
    Ok(())
}
