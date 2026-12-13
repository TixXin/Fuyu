use std::collections::HashSet;

use crate::kernel::{
    reminders::{Reminder, ReminderIcon},
    Locale,
};

use super::super::hooks_state::{AgentHooksState, HookInstallState};

pub(crate) const AUTO_HOOK_REMINDER_SOURCE: &str = "agent-hooks";
pub(crate) const AUTO_HOOK_REMINDER_PREFIX: &str = "agent-hooks:";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AutoHookOptions {
    pub(crate) install: bool,
    pub(crate) update: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct HookWork {
    pub(crate) fix: Vec<String>,
    pub(crate) install: Vec<String>,
    pub(crate) scripts_outdated: bool,
}

pub(crate) fn hook_state_of(state: &AgentHooksState, provider: &str) -> Option<HookInstallState> {
    state.agents.get(provider).copied()
}

pub(crate) fn hook_work(state: &AgentHooksState, providers: &[&str], hidden: &[String]) -> HookWork {
    let enabled: Vec<&str> = providers
        .iter()
        .copied()
        .filter(|provider| !hidden.iter().any(|item| item == provider))
        .collect();
    HookWork {
        fix: enabled
            .iter()
            .copied()
            .filter(|provider| hook_state_of(state, provider) == Some(HookInstallState::Outdated))
            .map(str::to_owned)
            .collect(),
        install: enabled
            .iter()
            .copied()
            .filter(|provider| hook_state_of(state, provider) == Some(HookInstallState::NotInstalled))
            .map(str::to_owned)
            .collect(),
        scripts_outdated: state.scripts_outdated,
    }
}

pub(crate) fn any_hook_installed(state: &AgentHooksState, providers: &[&str]) -> bool {
    providers
        .iter()
        .any(|provider| hook_state_of(state, provider).is_some_and(HookInstallState::is_installed))
}

pub(crate) fn repair_targets(state: &AgentHooksState, providers: &[&str], hidden: &[String]) -> Vec<String> {
    let work = hook_work(state, providers, hidden);
    if !work.fix.is_empty() || !work.scripts_outdated {
        return work.fix;
    }
    providers
        .iter()
        .copied()
        .filter(|provider| {
            !hidden.iter().any(|item| item == provider)
                && hook_state_of(state, provider).is_some_and(HookInstallState::is_installed)
        })
        .take(1)
        .map(str::to_owned)
        .collect()
}

pub(crate) fn auto_hook_key(state: &AgentHooksState, provider: &str) -> String {
    let label = match hook_state_of(state, provider) {
        Some(HookInstallState::Absent) => "absent",
        Some(HookInstallState::NotInstalled) => "notInstalled",
        Some(HookInstallState::Outdated) => "outdated",
        Some(HookInstallState::Current) => "current",
        Some(HookInstallState::Disabled) => "disabled",
        None => "unknown",
    };
    format!("{provider}:{label}:{}", state.scripts_outdated)
}

pub(crate) fn auto_hook_targets(
    state: &AgentHooksState,
    providers: &[&str],
    hidden: &[String],
    options: AutoHookOptions,
    tried: &HashSet<String>,
) -> Vec<String> {
    if !any_hook_installed(state, providers) {
        return Vec::new();
    }
    let work = hook_work(state, providers, hidden);
    let mut combined: Vec<String> = Vec::new();
    if options.update {
        for item in repair_targets(state, providers, hidden) {
            if !combined.contains(&item) {
                combined.push(item);
            }
        }
    }
    if options.install {
        for item in work.install {
            if !combined.contains(&item) {
                combined.push(item);
            }
        }
    }
    combined
        .into_iter()
        .filter(|provider| !tried.contains(&auto_hook_key(state, provider)))
        .collect()
}

pub(crate) fn allows_auto_hooks(dev_build: bool, home_source: Option<crate::home_dir::Source>) -> bool {
    !dev_build && home_source.is_some_and(crate::home_dir::allows_auto_hooks)
}

pub(crate) fn provider_label(provider: &str) -> &str {
    match provider {
        "codex" => "Codex",
        "claudeCode" => "Claude Code",
        "workbuddy" => "WorkBuddy",
        "antigravity" => "Antigravity",
        "dsh" => "DeepSeek Harness",
        "opencode" => "opencode",
        "qoder" => "Qoder",
        "codebuddy" => "CodeBuddy",
        "qwen" => "Qwen Code",
        "trae" => "TRAE",
        "traeCn" => "TRAE CN",
        "zcode" => "ZCode",
        "kimiCode" => "Kimi Code",
        "mimo" => "MiMo Code",
        "grok" => "Grok CLI",
        "copilot" => "GitHub Copilot CLI",
        "droid" => "Droid",
        "pi" => "pi",
        "cursor" => "Cursor",
        "doubao" => "Doubao",
        "hermes" => "Hermes",
        other => other,
    }
}

pub(crate) fn format_auto_hook_reminder(
    before: &AgentHooksState,
    after: &AgentHooksState,
    targets: &[String],
    locale: Locale,
) -> Option<Reminder> {
    let done: Vec<&str> = targets
        .iter()
        .map(String::as_str)
        .filter(|provider| hook_state_of(after, provider) == Some(HookInstallState::Current))
        .collect();
    if done.is_empty() {
        return None;
    }
    let added: Vec<&str> = done
        .iter()
        .copied()
        .filter(|provider| hook_state_of(before, provider) == Some(HookInstallState::NotInstalled))
        .collect();
    let join = match locale {
        Locale::Chinese => "、",
        Locale::English => ", ",
    };
    let names = |list: &[&str]| list.iter().map(|id| provider_label(id)).collect::<Vec<_>>().join(join);
    let title = if !added.is_empty() {
        match locale {
            Locale::Chinese => format!("已连接 {}", names(&added)),
            Locale::English => format!("Connected {}", names(&added)),
        }
    } else {
        match locale {
            Locale::Chinese => format!("已更新 {} 的连接", names(&done)),
            Locale::English => format!("Updated the connection for {}", names(&done)),
        }
    };
    let detail = match locale {
        Locale::Chinese => "重启后生效。".to_owned(),
        Locale::English => "Restart to apply.".to_owned(),
    };
    let suffix = done.join(",");
    Some(Reminder {
        id: format!("{AUTO_HOOK_REMINDER_PREFIX}{suffix}"),
        source: AUTO_HOOK_REMINDER_SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(detail),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    })
}

pub(crate) fn should_keep_awake_for_agents<'a>(
    phases: impl IntoIterator<Item = &'a str>,
    enabled: bool,
    approval_pending: bool,
) -> bool {
    if !enabled {
        return false;
    }
    if approval_pending {
        return true;
    }
    phases.into_iter().any(|phase| phase == "running" || phase == "waiting")
}

#[cfg(test)]
#[path = "auto_hooks_tests.rs"]
mod tests;
