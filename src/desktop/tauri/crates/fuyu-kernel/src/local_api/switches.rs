use super::routes::ApiError;
use crate::builtins::BuiltinRegistry;

const FEATURES: &[(&str, &str, &str)] = &[
    ("todos.", "todos", "Todos are switched off in Fuyu."),
    ("note.", "todos", "Todos are switched off in Fuyu."),
    ("agentStatus.", "agents", "AI Agent is switched off in Fuyu."),
    ("clipboard.change", "agents", "AI Agent is switched off in Fuyu, so nobody can be asked to allow clipboard changes."),
    ("clipboard.", "clipboard", "The clipboard is switched off in Fuyu."),
    ("notify", "messages", "Messages are switched off in Fuyu."),
    ("activities.", "messages", "Messages are switched off in Fuyu."),
    ("ask", "agents", "AI Agent is switched off in Fuyu, so questions have nowhere to show."),
];

pub(super) fn check_with(method: &str, enabled: impl Fn(&str) -> bool) -> Result<(), ApiError> {
    match FEATURES.iter().find(|(prefix, plugin, _)| method.starts_with(prefix) && !enabled(plugin)) {
        Some(&(_, _, message)) => Err(ApiError::new(503, message)),
        None => Ok(()),
    }
}

pub(super) fn check(method: &str, builtins: &BuiltinRegistry) -> Result<(), ApiError> {
    check_with(method, |plugin| builtins.is_enabled(plugin))
}
