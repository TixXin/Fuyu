use std::{
    collections::BTreeMap,
    ffi::OsString,
    fs,
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};

use super::{
    clear_left_folders, expand_user_path, read_persisted_file, require_settings_window, resolve_entries, save_to_disk,
    validate_override, with_test_overrides, ConfigDirSource, FILE_NAME, PROVIDERS,
};
use crate::agent_status::{
    antigravity, claude_code, codex, codex_usage, copilot, cursor, droid, dsh,
    harness::{HookEnv, ScanRoots},
    hermes,
    hooks_state::HookInstallState,
    kimi_code, mcp_config, opencode, pi, reply_marker, workbuddy, zcode,
};

struct TempDir(PathBuf);

impl TempDir {
    fn new(label: &str) -> Self {
        let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
        let path = std::env::temp_dir().join(format!("fuyu-agent-cfg-{label}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn expands_tilde_and_rejects_relative_or_file_paths() {
    let temp = TempDir::new("validate");
    let home = temp.0.join("home");
    fs::create_dir_all(&home).unwrap();
    let file = temp.0.join("not-a-dir.txt");
    fs::write(&file, b"hello").unwrap();

    assert_eq!(expand_user_path("~/custom-claude", &home), Some(home.join("custom-claude")));
    assert_eq!(expand_user_path("relative/path", &home), None);
    assert_eq!(validate_override("claudeCode", Some("   "), &home).unwrap(), None);
    assert_eq!(validate_override("claudeCode", Some("~/custom-claude"), &home).unwrap(), Some(home.join("custom-claude")));

    assert_eq!(validate_override("unknownAgent", Some("~/x"), &home).unwrap_err().code(), "agentConfigDirs.unknownProvider");
    assert_eq!(validate_override("claudeCode", Some("relative"), &home).unwrap_err().code(), "agentConfigDirs.notAbsolute");
    assert_eq!(validate_override("claudeCode", Some(file.to_str().unwrap()), &home).unwrap_err().code(), "agentConfigDirs.notDirectory");
}

#[test]
fn override_beats_env_and_env_beats_default() {
    let temp = TempDir::new("priority");
    let home = temp.0.join("home");
    let env_dir = temp.0.join("env-claude");
    let custom_dir = temp.0.join("custom-claude");
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&env_dir).unwrap();
    fs::create_dir_all(&custom_dir).unwrap();

    let env = |name: &str| (name == "CLAUDE_CONFIG_DIR").then(|| OsString::from(&env_dir));
    let no_env = |_name: &str| Option::<OsString>::None;

    let default_entries = resolve_entries(&home, &BTreeMap::new(), &no_env);
    let claude_default = default_entries.iter().find(|e| e.provider == "claudeCode").unwrap();
    assert_eq!(claude_default.source, ConfigDirSource::Default);
    assert_eq!(PathBuf::from(&claude_default.effective_path), home.join(".claude"));
    assert!(!claude_default.exists);

    let env_entries = resolve_entries(&home, &BTreeMap::new(), &env);
    let claude_env = env_entries.iter().find(|e| e.provider == "claudeCode").unwrap();
    assert_eq!(claude_env.source, ConfigDirSource::Env);
    assert_eq!(PathBuf::from(&claude_env.effective_path), env_dir);
    assert!(claude_env.exists);

    let mut overrides = BTreeMap::new();
    overrides.insert("claudeCode".to_owned(), custom_dir.clone());
    let override_entries = resolve_entries(&home, &overrides, &env);
    let claude_override = override_entries.iter().find(|e| e.provider == "claudeCode").unwrap();
    assert_eq!(claude_override.source, ConfigDirSource::Override);
    assert_eq!(PathBuf::from(&claude_override.effective_path), custom_dir);
    assert_eq!(claude_override.override_path.as_deref(), Some(custom_dir.to_string_lossy().as_ref()));
    assert!(claude_override.exists);
}

#[test]
fn persists_and_reloads_overrides_ignoring_unknown_or_relative_entries() {
    let temp = TempDir::new("persist");
    let fuyu_home = temp.0.join("fuyu");
    let home = temp.0.join("home");
    let custom = temp.0.join("my-codex");
    fs::create_dir_all(&fuyu_home).unwrap();
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&custom).unwrap();

    let mut overrides = BTreeMap::new();
    overrides.insert("codex".to_owned(), custom.clone());
    save_to_disk(&fuyu_home, &overrides).unwrap();

    let loaded = read_persisted_file(&fuyu_home.join(FILE_NAME), Some(&home));
    assert_eq!(loaded.get("codex"), Some(&custom));

    fs::write(
        fuyu_home.join(FILE_NAME),
        r#"{"version":1,"overrides":{"codex":"~/codex-alt","bad":"relative","nope":"/abs"}}"#,
    )
    .unwrap();
    let filtered = read_persisted_file(&fuyu_home.join(FILE_NAME), Some(&home));
    assert_eq!(filtered.len(), 1);
    assert_eq!(filtered.get("codex"), Some(&home.join("codex-alt")));
}

#[test]
fn overrides_route_hooks_prompt_files_mcp_and_session_readers() {
    let temp = TempDir::new("routing");
    let home = temp.0.join("home");
    let app = temp.0.join("fuyu");
    let claude_custom = temp.0.join("claude-work");
    let codex_custom = temp.0.join("codex-work");
    let cursor_custom = temp.0.join("cursor-work");
    let antigravity_custom = temp.0.join("gemini-work");
    let workbuddy_custom = temp.0.join("wb-work");
    let dsh_custom = temp.0.join("dsh-work");
    let kimi_custom = temp.0.join("kimi-work");
    let copilot_custom = temp.0.join("copilot-work");
    let droid_custom = temp.0.join("droid-work");
    let pi_custom = temp.0.join("pi-work");
    let hermes_custom = temp.0.join("hermes-work");
    let opencode_custom = temp.0.join("opencode-work");
    let zcode_custom = temp.0.join("zcode-work");

    for dir in [
        &home,
        &app,
        &claude_custom,
        &codex_custom,
        &cursor_custom,
        &antigravity_custom,
        &workbuddy_custom,
        &dsh_custom,
        &kimi_custom,
        &copilot_custom,
        &droid_custom,
        &pi_custom,
        &hermes_custom,
        &opencode_custom,
        &zcode_custom,
    ] {
        fs::create_dir_all(dir).unwrap();
    }
    fs::create_dir_all(antigravity_custom.join("antigravity")).unwrap();

    let running = app.join(crate::agent_status::AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status = app.join(crate::agent_status::AGENT_STATUS_SCRIPT_FILE_NAME);
    let env = HookEnv { home_dir: &home, running_script: &running, status_script: &status };

    with_test_overrides(
        &[
            ("claudeCode", &claude_custom),
            ("codex", &codex_custom),
            ("cursor", &cursor_custom),
            ("antigravity", &antigravity_custom),
            ("workbuddy", &workbuddy_custom),
            ("dsh", &dsh_custom),
            ("kimiCode", &kimi_custom),
            ("copilot", &copilot_custom),
            ("droid", &droid_custom),
            ("pi", &pi_custom),
            ("hermes", &hermes_custom),
            ("opencode", &opencode_custom),
            ("zcode", &zcode_custom),
        ],
        || {
            assert_eq!(claude_code::config_dir(&home), claude_custom);
            assert_eq!(claude_code::prompt_files(&home), vec![claude_custom.join("CLAUDE.md")]);
            assert_eq!(codex_usage::codex_home(&home), codex_custom);
            assert_eq!(codex::prompt_files(&home), vec![codex_custom.join("AGENTS.md")]);
            assert_eq!(antigravity::prompt_files(&home), vec![antigravity_custom.join("config").join("plugins").join("fuyu").join("rules").join("AGENTS.md")]);
            assert_eq!(workbuddy::data_dirs(&home), vec![workbuddy_custom.clone()]);
            assert_eq!(workbuddy::prompt_files(&home), vec![workbuddy_custom.join("CODEBUDDY.md")]);
            assert_eq!(dsh::homes(&home), vec![dsh_custom.clone()]);
            assert_eq!(kimi_code::home(&home), kimi_custom);
            assert_eq!(copilot::home(&home), copilot_custom);
            assert_eq!(droid::home(&home), droid_custom);
            assert_eq!(pi::home(&home), pi_custom);
            assert_eq!(hermes::candidate_roots(&home, &|_| None), vec![hermes_custom.clone()]);
            assert_eq!(opencode::config_dir(&home, |_| None), opencode_custom);
            assert_eq!(opencode::data_dir(&home, |_| None), opencode_custom);
            assert_eq!(zcode::prompt_files(&home), vec![zcode_custom.join("AGENTS.md")]);

            assert_eq!(mcp_config::config_path(mcp_config::McpClient::ClaudeCode, &home), claude_custom.join(".claude.json"));
            assert_eq!(mcp_config::config_path(mcp_config::McpClient::Codex, &home), codex_custom.join("config.toml"));
            assert_eq!(mcp_config::config_path(mcp_config::McpClient::Cursor, &home), cursor_custom.join("mcp.json"));

            (claude_code::HARNESS.hooks.as_ref().unwrap().install)(&env).unwrap();
            assert!(claude_custom.join("settings.json").is_file());
            assert!(!home.join(".claude").join("settings.json").exists());
            assert_eq!((claude_code::HARNESS.hooks.as_ref().unwrap().check)(&env), HookInstallState::Current);
            (claude_code::HARNESS.hooks.as_ref().unwrap().uninstall)(&env).unwrap();
            assert_eq!((claude_code::HARNESS.hooks.as_ref().unwrap().check)(&env), HookInstallState::NotInstalled);

            (codex::HARNESS.hooks.as_ref().unwrap().install)(&env).unwrap();
            assert!(codex_custom.join("config.toml").is_file());
            assert!(!home.join(".codex").join("config.toml").exists());
            assert_eq!((codex::HARNESS.hooks.as_ref().unwrap().check)(&env), HookInstallState::Current);
            (codex::HARNESS.hooks.as_ref().unwrap().uninstall)(&env).unwrap();

            (cursor::HARNESS.hooks.as_ref().unwrap().install)(&env).unwrap();
            assert!(cursor_custom.join("hooks.json").is_file());
            assert!(!home.join(".cursor").join("hooks.json").exists());

            reply_marker::set_local(&home, true).unwrap();
            assert!(reply_marker::is_installed_in(&home));
            assert!(claude_custom.join("CLAUDE.md").is_file());
            assert!(codex_custom.join("AGENTS.md").is_file());
            assert!(!home.join(".claude").join("CLAUDE.md").exists());

            let roots = ScanRoots { home_dir: &home, local_app_dir: Some(&app) };
            assert!(super::super::harness::extra_sessions(&roots, 0, 1000).is_empty());
        },
    );
}

#[test]
fn only_settings_window_can_modify_config_dirs_and_providers_are_unique() {
    assert!(require_settings_window("settings").is_ok());
    assert!(require_settings_window("plugin-window-1").is_err());
    assert!(require_settings_window("main").is_err());

    let mut ids: Vec<&str> = PROVIDERS.iter().map(|spec| spec.id).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), PROVIDERS.len());
}

#[test]
fn changing_a_folder_takes_the_hooks_out_of_the_old_one() {
    let temp = TempDir::new("left");
    let (home, app) = (temp.0.join("home"), temp.0.join("fuyu"));
    let (old, new) = (temp.0.join("old"), temp.0.join("new"));
    for dir in [&home, &app, &old, &new, &home.join(".dsh")] {
        fs::create_dir_all(dir).unwrap();
    }
    let settings = old.join("settings.json");
    let own = "{\n  \"model\": \"opus\"\n}\n";
    fs::write(&settings, own).unwrap();
    let no_env = |_: &str| None::<OsString>;
    let entries = |dir: &PathBuf| resolve_entries(&home, &BTreeMap::from([("claudeCode".to_string(), dir.clone())]), &no_env);
    let (before, after) = (entries(&old), entries(&new));
    with_test_overrides(&[("claudeCode", &old)], || {
        let agents = ["claudeCode".to_string(), "dsh".to_string()];
        let installed = crate::agent_status::per_agent_hooks::install_in(&app, &home, &agents).unwrap();
        assert!(installed.results.iter().all(|result| result.error.is_none()));
        let with_hooks = fs::read_to_string(&settings).unwrap();
        assert_ne!(with_hooks, own);

        clear_left_folders(&app, &home, &before, &before).unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), with_hooks, "the same folder keeps its hooks");
        clear_left_folders(&app, &home, &before, &after).unwrap();
        assert_eq!(fs::read_to_string(&settings).unwrap(), own);
        assert!(home.join(".dsh/cordis.patch.yml").exists(), "agents whose folder stays are left alone");

        fs::write(&settings, "{ \"model\": ").unwrap();
        let error = clear_left_folders(&app, &home, &before, &after).unwrap_err();
        assert!(error.to_string().contains("claudeCode"), "a file that cannot be read is not passed over in silence");
    });

    let stuck = temp.0.join("stuck");
    let patch = stuck.join("cordis.patch.yml");
    fs::create_dir_all(&stuck).unwrap();
    let dsh = |dir: &PathBuf| resolve_entries(&home, &BTreeMap::from([("dsh".to_string(), dir.clone())]), &no_env);
    with_test_overrides(&[("dsh", &stuck)], || {
        crate::agent_status::per_agent_hooks::install_in(&app, &home, &["dsh".to_string()]).unwrap();
        fs::write(&patch, "- insert: [{ id: fuyu-island, name: \"@fuyu/dsh-plugin\" }, { id: mine, name: mine }]\n").unwrap();
        let error = clear_left_folders(&app, &home, &dsh(&stuck), &dsh(&new)).unwrap_err();
        assert_eq!(error.code(), "agentConfigDirs.oldHooks");
        assert_eq!(serde_json::to_value(&error).unwrap()["args"]["path"], stuck.to_string_lossy().as_ref());
    });
}

#[test]
fn writing_the_same_folder_another_way_keeps_its_hooks() {
    let temp = TempDir::new("spelling");
    let (home, app, dir) = (temp.0.join("home"), temp.0.join("fuyu"), temp.0.join("Work"));
    for folder in [&home, &app, &dir] {
        fs::create_dir_all(folder).unwrap();
    }
    let slash = std::path::MAIN_SEPARATOR;
    let mut spellings = vec![PathBuf::from(format!("{}{slash}{slash}", dir.display()))];
    if temp.0.join("wORK").is_dir() {
        spellings.push(temp.0.join("wORK"));
    }
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&dir, temp.0.join("link")).unwrap();
        spellings.push(temp.0.join("link"));
    }
    let entries = |dir: &PathBuf| resolve_entries(&home, &BTreeMap::from([("claudeCode".to_string(), dir.clone())]), &|_: &str| None::<OsString>);
    with_test_overrides(&[("claudeCode", &dir)], || {
        crate::agent_status::per_agent_hooks::install_in(&app, &home, &["claudeCode".to_string()]).unwrap();
        let with_hooks = fs::read_to_string(dir.join("settings.json")).unwrap();
        for spelling in &spellings {
            clear_left_folders(&app, &home, &entries(&dir), &entries(spelling)).unwrap();
            assert_eq!(fs::read_to_string(dir.join("settings.json")).unwrap(), with_hooks, "{}", spelling.display());
        }
    });
}
