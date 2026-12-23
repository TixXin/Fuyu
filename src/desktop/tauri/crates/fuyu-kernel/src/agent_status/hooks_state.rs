use std::{collections::BTreeMap, path::Path};

use serde::Serialize;
use serde_json::Value;

use super::claude_hooks::{claude_code_installed_entries, ApprovalHook};
use super::codex_hooks::{build_codex_hook_block, refuses_hook_tables, remove_managed_codex_hook_block, without_codex_hook_trust};
use super::{is_island_hook_text, json_text, normalize_windows_line_endings};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum HookInstallState {
    Absent,
    NotInstalled,
    Outdated,
    Current,
    Disabled,
}

impl HookInstallState {
    pub fn is_installed(self) -> bool {
        matches!(self, Self::Outdated | Self::Current)
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AgentHooksState {
    #[serde(flatten)]
    pub agents: BTreeMap<&'static str, HookInstallState>,
    pub scripts_outdated: bool,
}

pub fn claude_code_hooks_state(
    settings_json: Option<&str>,
    running_script_path: &Path,
    status_script_path: &Path,
    approval: Option<&ApprovalHook>,
) -> HookInstallState {
    let Some(config) = settings_json.and_then(|text| json_text::parse(text).ok())
    else {
        return HookInstallState::NotInstalled;
    };
    hook_entries_state(
        &config["hooks"],
        &claude_code_installed_entries(running_script_path, status_script_path, approval),
    )
}

pub fn hook_entries_state(hooks: &Value, expected: &[(&str, Value)]) -> HookInstallState {
    if !is_island_hook_text(&hooks.to_string()) {
        return HookInstallState::NotInstalled;
    }
    let all_current = expected.iter().all(|(event_name, entry)| {
        hooks[*event_name]
            .as_array()
            .is_some_and(|entries| entries.contains(entry))
    });
    if all_current {
        HookInstallState::Current
    } else {
        HookInstallState::Outdated
    }
}

const LEGACY_CODEX_STATUS_MESSAGE: &str = "Updating FocuSD agent status";
const CODEX_STATUS_MESSAGE: &str = "Updating Fuyu agent status";
const LEGACY_STATUS_LOCK_ERROR: &str = "Timed out waiting for the FocuSD agent status file lock.";
const STATUS_LOCK_ERROR: &str = "Timed out waiting for the Fuyu agent status file lock.";

pub fn codex_hooks_state(
    config_toml: Option<&str>,
    running_script_path: &Path,
    status_script_path: &Path,
    runs_async: Option<bool>,
) -> HookInstallState {
    let Some(config) = config_toml else {
        return HookInstallState::NotInstalled;
    };
    let broken = is_island_hook_text(config) && refuses_hook_tables(&remove_managed_codex_hook_block(config));
    let config = normalize_windows_line_endings(&without_codex_hook_trust(config)).replace(LEGACY_CODEX_STATUS_MESSAGE, CODEX_STATUS_MESSAGE);
    let holds = |async_start: bool| {
        let expected = build_codex_hook_block(running_script_path, status_script_path, async_start);
        config.contains(&normalize_windows_line_endings(&expected))
    };
    let current = match runs_async {
        Some(async_start) => holds(async_start),
        None => holds(false) || holds(true),
    };
    if current && !broken {
        HookInstallState::Current
    } else if is_island_hook_text(&config) {
        HookInstallState::Outdated
    } else {
        HookInstallState::NotInstalled
    }
}

pub fn script_outdated(
    installed: Option<&str>,
    bundled: &str,
    hooks_installed: bool,
) -> bool {
    match installed {
        Some(content) => {
            normalize_windows_line_endings(content).replace(LEGACY_STATUS_LOCK_ERROR, STATUS_LOCK_ERROR)
                != normalize_windows_line_endings(bundled)
        }
        None => hooks_installed,
    }
}
