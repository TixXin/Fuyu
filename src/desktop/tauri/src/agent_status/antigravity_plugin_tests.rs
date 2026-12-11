use super::*;
use crate::agent_status::antigravity::QUESTION_TOOL;

fn temp_home(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-antigravity-plugin-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn json_at(path: &Path) -> Value {
    serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_hooks_move_into_the_plugin_and_the_old_group_comes_out() {
    let home = temp_home("hooks");
    let running = home.join(".fuyu").join(crate::agent_status::AGENT_RUNNING_SCRIPT_FILE_NAME);
    let status = home.join(".fuyu").join(crate::agent_status::AGENT_STATUS_SCRIPT_FILE_NAME);
    let env = HookEnv { home_dir: &home, running_script: &running, status_script: &status };
    let gemini = home.join(".gemini");
    install_hooks(&env).unwrap();
    assert!(!dir(&gemini).exists());
    assert_eq!(hooks_state(&env), HookInstallState::Absent);

    fs::create_dir_all(gemini.join("antigravity-cli")).unwrap();
    assert_eq!(hooks_state(&env), HookInstallState::NotInstalled);
    let legacy = legacy_hooks_path(&gemini);
    fs::create_dir_all(legacy.parent().unwrap()).unwrap();
    fs::write(&legacy, r#"{"mine":{"enabled":true,"Stop":[{"type":"command","command":"x"}]},"fuyu":{"enabled":true,"Stop":[]}}"#).unwrap();
    assert_eq!(hooks_state(&env), HookInstallState::Outdated);

    install_hooks(&env).unwrap();
    install_hooks(&env).unwrap();
    assert_eq!(hooks_state(&env), HookInstallState::Current);
    assert_eq!(json_at(&legacy), json!({ "mine": { "enabled": true, "Stop": [{ "type": "command", "command": "x" }] } }));
    assert_eq!(fs::read_to_string(dir(&gemini).join("plugin.json")).unwrap(), manifest_text());
    assert!(dir(&gemini).join("rules").is_dir());
    let config = json_at(&dir(&gemini).join("hooks.json"));
    assert_eq!(config.as_object().unwrap().len(), 1);
    let group = &config[NAME];
    let command = |value: &Value| value["command"].as_str().unwrap().to_string();
    assert_eq!(group["enabled"], true);
    assert!(command(&group["SessionStart"][0]).contains("antigravity start"));
    assert!(command(&group["PreInvocation"][0]).contains("antigravity running"));
    assert!(command(&group["Stop"][0]).contains("antigravity stop"));
    assert!(command(&group["Stop"][1]).contains("fuyu-agent-status"));
    assert_eq!(group["PreToolUse"][0]["matcher"], QUESTION_TOOL);
    assert!(command(&group["PreToolUse"][0]["hooks"][0]).contains("antigravity ask"));
    assert_eq!(group["PostToolUse"][0]["matcher"], QUESTION_TOOL);
    assert!(command(&group["PostToolUse"][0]["hooks"][0]).contains("antigravity answered"));

    fs::write(gemini.join("config").join("config.json"), r#"{"plugins":{"fuyu":{"enabled":false}}}"#).unwrap();
    assert!(turned_off(&gemini));
    assert_eq!(hooks_state(&env), HookInstallState::Disabled);
    install_hooks(&env).unwrap();
    assert_eq!(json_at(&gemini.join("config").join("config.json"))["plugins"]["fuyu"]["enabled"], false);
    fs::remove_file(gemini.join("config").join("config.json")).unwrap();

    fs::write(rules_path(&gemini), "marker\n").unwrap();
    uninstall_hooks(&env).unwrap();
    assert!(!dir(&gemini).join("hooks.json").exists() && rules_path(&gemini).is_file());
    assert_eq!(hooks_state(&env), HookInstallState::NotInstalled);
    fs::remove_file(rules_path(&gemini)).unwrap();
    prune(&gemini).unwrap();
    assert!(!dir(&gemini).exists());
    assert_eq!(json_at(&legacy)["mine"]["Stop"][0]["command"], "x");
    fs::remove_dir_all(&home).unwrap();
}

#[test]
fn only_the_plugins_own_rules_file_counts_as_its_rules() {
    let gemini = Path::new("/h/.gemini");
    assert!(is_rules_path(&rules_path(gemini)));
    assert!(!is_rules_path(&gemini.join("GEMINI.md")));
    assert!(!is_rules_path(Path::new("/h/.gemini/config/plugins/other/rules/AGENTS.md")));
    assert!(!is_rules_path(Path::new("/h/.codex/rules/AGENTS.md")));
}
