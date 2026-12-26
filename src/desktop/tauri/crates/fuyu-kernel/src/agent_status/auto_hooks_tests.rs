use std::collections::{BTreeMap, HashSet};

use crate::locale::Locale;
use fuyu_base::home_dir::Source;

use super::*;

const PROVIDERS: [&str; 5] = ["codex", "claudeCode", "qoder", "dsh", "grok"];
const AUTO: AutoHookOptions = AutoHookOptions { install: true, update: true };

fn hooks_state(entries: &[(&'static str, HookInstallState)], scripts_outdated: bool) -> AgentHooksState {
    AgentHooksState {
        agents: entries.iter().copied().collect::<BTreeMap<_, _>>(),
        scripts_outdated,
    }
}

#[test]
fn hook_work_lists_outdated_and_missing_hooks_of_enabled_agents() {
    let state = hooks_state(
        &[
            ("codex", HookInstallState::Current),
            ("claudeCode", HookInstallState::Outdated),
            ("qoder", HookInstallState::NotInstalled),
            ("dsh", HookInstallState::Outdated),
            ("grok", HookInstallState::NotInstalled),
        ],
        false,
    );
    let hidden = vec!["dsh".to_owned(), "grok".to_owned()];
    assert_eq!(
        hook_work(&state, &PROVIDERS, &hidden),
        HookWork {
            fix: vec!["claudeCode".to_owned()],
            install: vec!["qoder".to_owned()],
            scripts_outdated: false,
        }
    );
}

#[test]
fn outdated_scripts_alone_are_repaired_through_one_connected_agent() {
    let state = hooks_state(
        &[
            ("codex", HookInstallState::Absent),
            ("claudeCode", HookInstallState::Current),
            ("qoder", HookInstallState::Current),
        ],
        true,
    );
    assert_eq!(repair_targets(&state, &PROVIDERS, &[]), vec!["claudeCode"]);
    let current = AgentHooksState { scripts_outdated: false, ..state };
    assert!(repair_targets(&current, &PROVIDERS, &[]).is_empty());
}

#[test]
fn nothing_is_set_up_automatically_when_no_hooks_were_installed() {
    let state = hooks_state(
        &[
            ("codex", HookInstallState::NotInstalled),
            ("claudeCode", HookInstallState::NotInstalled),
            ("qoder", HookInstallState::NotInstalled),
        ],
        false,
    );
    assert!(auto_hook_targets(&state, &PROVIDERS, &[], AUTO, &HashSet::new()).is_empty());
}

#[test]
fn new_agents_and_outdated_hooks_follow_their_own_switch() {
    let state = hooks_state(
        &[
            ("codex", HookInstallState::Current),
            ("claudeCode", HookInstallState::Outdated),
            ("qoder", HookInstallState::NotInstalled),
            ("dsh", HookInstallState::Absent),
            ("grok", HookInstallState::NotInstalled),
        ],
        false,
    );
    let hidden = vec!["grok".to_owned()];
    assert_eq!(
        auto_hook_targets(&state, &PROVIDERS, &hidden, AUTO, &HashSet::new()),
        vec!["claudeCode", "qoder"]
    );
    assert_eq!(
        auto_hook_targets(&state, &PROVIDERS, &hidden, AutoHookOptions { install: false, update: true }, &HashSet::new()),
        vec!["claudeCode"]
    );
    assert_eq!(
        auto_hook_targets(&state, &PROVIDERS, &hidden, AutoHookOptions { install: true, update: false }, &HashSet::new()),
        vec!["qoder"]
    );
}

#[test]
fn agent_tried_in_same_state_is_not_retried_until_state_changes() {
    let state = hooks_state(&[("codex", HookInstallState::Current), ("dsh", HookInstallState::Outdated)], false);
    let mut tried = HashSet::new();
    tried.insert(auto_hook_key(&state, "dsh"));
    assert!(auto_hook_targets(&state, &PROVIDERS, &[], AUTO, &tried).is_empty());

    let changed = hooks_state(&[("codex", HookInstallState::Current), ("dsh", HookInstallState::NotInstalled)], false);
    assert_eq!(auto_hook_targets(&changed, &PROVIDERS, &[], AUTO, &tried), vec!["dsh"]);
}

#[test]
fn automatic_hook_setup_skips_dev_builds_env_override_and_unknown_source() {
    assert!(allows_auto_hooks(false, Some(Source::Default)));
    assert!(allows_auto_hooks(false, Some(Source::Pointer)));
    assert!(allows_auto_hooks(false, Some(Source::Portable)));
    assert!(allows_auto_hooks(false, Some(Source::AppData)));
    assert!(!allows_auto_hooks(false, Some(Source::Env)));
    assert!(!allows_auto_hooks(true, Some(Source::Default)));
    assert!(!allows_auto_hooks(false, None));
}

#[test]
fn disabled_plugin_is_never_auto_installed_again() {
    let state = hooks_state(
        &[
            ("codex", HookInstallState::Current),
            ("claudeCode", HookInstallState::Disabled),
            ("qoder", HookInstallState::NotInstalled),
        ],
        true,
    );
    assert_eq!(
        hook_work(&state, &PROVIDERS, &[]),
        HookWork {
            fix: Vec::new(),
            install: vec!["qoder".to_owned()],
            scripts_outdated: true,
        }
    );
    assert_eq!(auto_hook_targets(&state, &PROVIDERS, &[], AUTO, &HashSet::new()), vec!["codex", "qoder"]);
}

#[test]
fn formats_connected_and_updated_hook_reminders_in_both_languages() {
    let before = hooks_state(
        &[
            ("codex", HookInstallState::Current),
            ("claudeCode", HookInstallState::Outdated),
            ("qoder", HookInstallState::NotInstalled),
        ],
        false,
    );
    let after = hooks_state(
        &[
            ("codex", HookInstallState::Current),
            ("claudeCode", HookInstallState::Current),
            ("qoder", HookInstallState::Current),
        ],
        false,
    );
    let targets = vec!["claudeCode".to_owned(), "qoder".to_owned()];
    let zh = format_auto_hook_reminder(&before, &after, &targets, Locale::Chinese).unwrap();
    assert_eq!(zh.title, "已连接 Qoder");
    assert_eq!(zh.detail.as_deref(), Some("重启后生效。"));
    assert!(zh.completable && !zh.snoozable);

    let update_only = vec!["claudeCode".to_owned()];
    let en = format_auto_hook_reminder(&before, &after, &update_only, Locale::English).unwrap();
    assert_eq!(en.title, "Updated the connection for Claude Code");
    assert_eq!(en.detail.as_deref(), Some("Restart to apply."));
}

#[test]
fn a_changed_codex_connection_says_the_new_hooks_need_trust() {
    let of = |codex| hooks_state(&[("codex", codex), ("claudeCode", HookInstallState::Current)], false);
    let targets = vec!["codex".to_owned()];
    let detail = |before, locale| {
        format_auto_hook_reminder(&of(before), &of(HookInstallState::Current), &targets, locale).unwrap().detail.unwrap()
    };
    for before in [HookInstallState::Outdated, HookInstallState::NotInstalled] {
        assert!(detail(before, Locale::Chinese).contains("「Hooks need review」时，选「Trust all and continue」"));
        assert!(detail(before, Locale::English).contains("shows “Hooks need review”, choose “Trust all and continue”"));
    }
    assert_eq!(detail(HookInstallState::Current, Locale::Chinese), "重启后生效。");
}

#[test]
fn keep_awake_requires_enabled_and_active_waiting_or_pending_approval() {
    assert!(!should_keep_awake_for_agents(["running"], false, false));
    assert!(!should_keep_awake_for_agents(Vec::<&str>::new(), true, false));
    assert!(!should_keep_awake_for_agents(["completed", "idle"], true, false));
    assert!(should_keep_awake_for_agents(["running"], true, false));
    assert!(should_keep_awake_for_agents(["waiting"], true, false));
    assert!(should_keep_awake_for_agents(Vec::<&str>::new(), true, true));
    assert!(!should_keep_awake_for_agents(Vec::<&str>::new(), false, true));
}
