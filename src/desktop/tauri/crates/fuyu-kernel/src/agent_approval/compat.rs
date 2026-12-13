use std::path::{Path, PathBuf};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    PermissionRequest,
    PreToolUse(&'static str),
    Behavior,
    None,
}

pub fn compat_reply(provider: &str) -> Option<Reply> {
    crate::agent_status::claude_compat::compat_reply(provider)
}

pub fn compat_input(provider: &str, input: &mut Value) {
    crate::agent_status::claude_compat::compat_input(provider, input);
}

pub fn claimed_elsewhere(body: &[u8], home_dir: Option<&Path>) -> Option<&'static str> {
    crate::agent_status::claude_compat::claimed_elsewhere(body, home_dir)
}

pub fn codex_reviews_its_own_approvals(session_id: &str, rollout: Option<&Path>) -> bool {
    crate::agent_status::codex::reviews_its_own_approvals(session_id, rollout)
}

pub fn user_home_dir() -> Result<PathBuf, String> {
    crate::agent_status::env::windows_home_dir()
}
