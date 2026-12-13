use std::{fs, path::PathBuf};

use super::*;
use crate::agent_status::hooks_state::HookInstallState;

fn temp_root(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-per-agent-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn state_of(app_dir: &Path, home: &Path, provider: &str) -> HookInstallState {
    with_env(app_dir, home, |env| (find_hooks(provider).unwrap().check)(env))
}

#[test]
fn installs_only_the_named_agent() {
    let root = temp_root("only");
    let home = root.join("home");
    let app_dir = root.join("fuyu");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();

    let result = install_in(&app_dir, &home, &["claudeCode".to_string()]).unwrap();

    assert_eq!(result.results.len(), 1);
    assert_eq!(result.results[0].provider, "claudeCode");
    assert_eq!(result.results[0].error, None);
    assert_eq!(state_of(&app_dir, &home, "claudeCode"), HookInstallState::Current);
    assert_eq!(state_of(&app_dir, &home, "codex"), HookInstallState::NotInstalled);
    assert!(app_dir.join(AGENT_STATUS_SCRIPT_FILE_NAME).exists());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn an_unknown_agent_does_not_stop_the_others() {
    let root = temp_root("unknown");
    let home = root.join("home");
    let app_dir = root.join("fuyu");
    fs::create_dir_all(home.join(".claude")).unwrap();

    let providers = ["nope".to_string(), "claudeCode".to_string()];
    let result = install_in(&app_dir, &home, &providers).unwrap();

    assert!(result.results[0].error.as_deref().is_some_and(|error| error.contains("nope")));
    assert_eq!(result.results[1].error, None);
    assert_eq!(state_of(&app_dir, &home, "claudeCode"), HookInstallState::Current);
    assert_eq!(result.dsh_bridge, None);
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn uninstalls_only_the_named_agent() {
    let root = temp_root("uninstall");
    let home = root.join("home");
    let app_dir = root.join("fuyu");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".codex")).unwrap();
    install_in(&app_dir, &home, &["claudeCode".to_string(), "codex".to_string()]).unwrap();

    uninstall_in(&app_dir, &home, "codex").unwrap();

    assert_eq!(state_of(&app_dir, &home, "codex"), HookInstallState::NotInstalled);
    assert_eq!(state_of(&app_dir, &home, "claudeCode"), HookInstallState::Current);
    assert!(app_dir.join(AGENT_RUNNING_SCRIPT_FILE_NAME).exists());
    assert!(uninstall_in(&app_dir, &home, "nope").is_err());
    fs::remove_dir_all(&root).unwrap();
}

#[test]
fn automatic_install_under_env_home_leaves_existing_global_hooks_untouched() {
    let root = temp_root("env-auto-guard");
    let home = root.join("home");
    let real_app = root.join("real-fuyu");
    let env_app = root.join("env-fuyu");
    for dir in [
        ".claude",
        ".codex",
        ".cursor",
        ".config/opencode/plugin",
        ".copilot",
        ".gemini/antigravity",
        ".grok",
        ".dsh",
    ] {
        fs::create_dir_all(home.join(dir)).unwrap();
    }

    let providers: Vec<String> = [
        "claudeCode",
        "codex",
        "cursor",
        "opencode",
        "copilot",
        "antigravity",
        "grok",
        "dsh",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    install_in(&real_app, &home, &providers).unwrap();

    let watched = [
        home.join(".claude/settings.json"),
        home.join(".codex/config.toml"),
        home.join(".cursor/hooks.json"),
        home.join(".config/opencode/plugin/fuyu-island.js"),
        home.join(".copilot/hooks/fuyu-island.json"),
        home.join(".gemini/config/hooks.json"),
        home.join(".grok/hooks/fuyu-island.json"),
        home.join(".dsh/cordis.patch.yml"),
    ];
    let before: Vec<(PathBuf, Option<String>)> = watched
        .iter()
        .map(|path| (path.clone(), fs::read_to_string(path).ok()))
        .collect();
    assert!(before.iter().any(|(_, text)| text.is_some()));

    let allow_auto = crate::agent_status::may_auto_change_hooks_for(None, fuyu_base::home_dir::Source::Env);
    assert!(!allow_auto);
    let auto_result = install_in_with_mode(&env_app, &home, &providers, true, allow_auto).unwrap();
    assert!(auto_result.results.is_empty());
    assert!(auto_result.dsh_bridge.is_none());
    assert!(!env_app.exists());
    for (path, expected) in &before {
        assert_eq!(fs::read_to_string(path).ok().as_deref(), expected.as_deref(), "{}", path.display());
    }

    let manual = install_in_with_mode(&env_app, &home, &["claudeCode".to_string()], false, allow_auto).unwrap();
    assert_eq!(manual.results.len(), 1);
    assert_eq!(manual.results[0].error, None);
    assert_eq!(state_of(&env_app, &home, "claudeCode"), HookInstallState::Current);

    fs::remove_dir_all(&root).unwrap();
}
