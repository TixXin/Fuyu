use std::{collections::BTreeSet, path::Path};

use serde_json::{json, Value};

use super::super::builtins::{catalog, read_config, read_disabled};
use super::{migrate, off_without_grant, Migration, LOCAL_API_FILE, MARKER, MIGRATIONS, V2_STATE};

const DEFAULT_OFF: [&str; 6] = ["cc-connect", "center-pattern", "claude-usage", "local-api", "session-ring", "ssh-tunnel"];
const OFF_AND_NEWER_THAN_V2: [&str; 4] = ["caps-lock", "ask", "app-notices", "text-actions"];
const ALL_MIGRATED: [&str; 7] = ["focusd.cc-connect", "focusd.center-pattern", "focusd.claude-usage", "focusd.local-api", "focusd.session-ring", "focusd.ssh-proxy-tunnel", "focusd.timer"];

fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("fuyu-v2-builtins-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("plugins-v3")).unwrap();
    dir
}

fn timer() -> &'static Migration {
    &MIGRATIONS[0]
}

fn ids(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(|id| (*id).to_owned()).collect()
}

fn marker_of(home: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(home.join("plugins-v3").join(MARKER)).unwrap()).unwrap()
}

#[test]
fn migrates_once_into_plugins_yml() {
    let home = scratch("once");
    let file = home.join("plugins-v3").join("plugins.yml");
    std::fs::write(home.join(V2_STATE), json!({ "plugins": { "focusd.timer": { "enabled": false, "settings": { "sound": false } } } }).to_string()).unwrap();
    migrate(&home, &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "- id: timer\n  disabled: true\n  config:\n    sound: false\n- id: claude-usage\n  disabled: true\n- id: cc-connect\n  disabled: true\n- id: session-ring\n  disabled: true\n- id: local-api\n  disabled: true\n- id: ssh-tunnel\n  disabled: true\n- id: center-pattern\n  disabled: true\n");
    std::fs::write(&file, "[]\n").unwrap();
    migrate(&home, &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "[]\n");
    let marker: Value = serde_json::from_str(&std::fs::read_to_string(home.join("plugins-v3").join(MARKER)).unwrap()).unwrap();
    assert_eq!(marker, json!({ "format": 1, "migrated": ALL_MIGRATED }));
}

#[test]
fn without_old_settings_only_the_plugins_that_were_off_unless_granted_start_off() {
    let home = scratch("fresh");
    let file = home.join("plugins-v3").join("plugins.yml");
    migrate(&home, &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), "- id: claude-usage\n  disabled: true\n- id: cc-connect\n  disabled: true\n- id: session-ring\n  disabled: true\n- id: local-api\n  disabled: true\n- id: ssh-tunnel\n  disabled: true\n- id: center-pattern\n  disabled: true\n");
    assert!(home.join("plugins-v3").join(MARKER).exists());
}

#[test]
fn builtins_json_marks_exactly_the_plugins_that_were_off_in_v2() {
    let catalog = catalog();
    let off: BTreeSet<String> = catalog.iter().filter(|plugin| plugin.default_off).map(|plugin| plugin.id.clone()).collect();
    assert_eq!(off, ids(&DEFAULT_OFF).union(&ids(&OFF_AND_NEWER_THAN_V2)).cloned().collect());
    for migration in MIGRATIONS {
        assert!(catalog.iter().any(|plugin| plugin.id == migration.v3), "{} is not in builtins.json", migration.v3);
    }
    assert!(!off_without_grant(&catalog, timer()));
}

#[test]
fn from_v0_3_10_with_old_grants_keeps_each_switch_and_carries_the_settings() {
    let home = scratch("v0310-granted");
    let dir = home.join("plugins-v3");
    let file = dir.join("plugins.yml");
    std::fs::write(&file, "- id: timer\n  disabled: true\n").unwrap();
    std::fs::write(dir.join(MARKER), r#"{ "format": 1, "migrated": ["focusd.timer"] }"#).unwrap();
    std::fs::write(
        home.join(V2_STATE),
        json!({ "plugins": {
            "focusd.timer": { "enabled": true },
            "focusd.claude-usage": { "enabled": true, "settings": { "codex": true, "show": "remaining" } },
            "focusd.cc-connect": { "enabled": false, "settings": { "path": "D:\\cc-connect.exe" } },
            "focusd.center-pattern": { "enabled": true, "settings": { "pattern": "pet", "pet": "noir" } }
        } })
        .to_string(),
    )
    .unwrap();
    std::fs::write(home.join(LOCAL_API_FILE), r#"{ "enabled": true, "allowWrite": true, "port": 39271 }"#).unwrap();
    migrate(&home, &file);
    assert_eq!(read_disabled(&file), ids(&["cc-connect", "session-ring", "ssh-tunnel", "timer"]));
    let config = read_config(&file);
    assert_eq!(Value::Object(config["claude-usage"].clone()), json!({ "codex": true, "show": "remaining" }));
    assert_eq!(Value::Object(config["cc-connect"].clone()), json!({ "path": "D:\\cc-connect.exe" }));
    assert_eq!(Value::Object(config["center-pattern"].clone()), json!({ "pattern": "pet", "pet": "noir" }));
    assert_eq!(Value::Object(config["local-api"].clone()), json!({ "allowWrite": true }));
    assert!(!config.contains_key("timer"));
    assert_eq!(marker_of(&home), json!({ "format": 1, "migrated": ALL_MIGRATED }));
}

#[test]
fn from_v0_3_10_without_old_grants_the_six_start_off_and_the_timer_is_left_alone() {
    let home = scratch("v0310-bare");
    let dir = home.join("plugins-v3");
    let file = dir.join("plugins.yml");
    std::fs::write(dir.join(MARKER), r#"{ "format": 1, "migrated": ["focusd.timer"] }"#).unwrap();
    std::fs::write(home.join(V2_STATE), json!({ "plugins": { "focusd.timer": { "enabled": false } } }).to_string()).unwrap();
    migrate(&home, &file);
    assert_eq!(read_disabled(&file), ids(&DEFAULT_OFF));
    assert!(read_config(&file).is_empty());
    assert_eq!(marker_of(&home), json!({ "format": 1, "migrated": ALL_MIGRATED }));
}

#[test]
fn a_new_install_starts_with_the_six_off_and_the_timer_on() {
    let home = scratch("new-install");
    let file = home.join("plugins-v3").join("plugins.yml");
    migrate(&home, &file);
    assert_eq!(read_disabled(&file), ids(&DEFAULT_OFF));
    assert!(read_config(&file).is_empty());
    assert_eq!(marker_of(&home), json!({ "format": 1, "migrated": ALL_MIGRATED }));
    std::fs::write(&file, "[]\n").unwrap();
    migrate(&home, &file);
    assert!(read_disabled(&file).is_empty());
}

#[test]
fn a_beta_install_that_already_migrated_is_not_touched() {
    let home = scratch("beta");
    let dir = home.join("plugins-v3");
    let file = dir.join("plugins.yml");
    let yml = "- id: claude-usage\n  config:\n    show: remaining\n- id: session-ring\n  disabled: true\n";
    std::fs::write(&file, yml).unwrap();
    let marker = json!({ "format": 1, "migrated": ALL_MIGRATED }).to_string();
    std::fs::write(dir.join(MARKER), &marker).unwrap();
    std::fs::write(home.join(V2_STATE), json!({ "plugins": { "focusd.claude-usage": { "enabled": false }, "focusd.local-api": { "enabled": true } } }).to_string()).unwrap();
    migrate(&home, &file);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), yml);
    assert_eq!(std::fs::read_to_string(dir.join(MARKER)).unwrap(), marker);
}

#[test]
fn a_dev_build_without_a_marker_keeps_a_built_in_already_switched_on_in_v3() {
    let home = scratch("dev-no-marker");
    let file = home.join("plugins-v3").join("plugins.yml");
    let yml = "- id: cc-connect\n  config:\n    path: \"D:\\\\cc-connect.exe\"\n";
    std::fs::write(&file, yml).unwrap();
    migrate(&home, &file);
    assert_eq!(read_disabled(&file), ids(&["center-pattern", "claude-usage", "local-api", "session-ring", "ssh-tunnel"]));
    assert_eq!(Value::Object(read_config(&file)["cc-connect"].clone()), json!({ "path": "D:\\cc-connect.exe" }));
    assert!(std::fs::read_to_string(&file).unwrap().starts_with(yml));
    assert_eq!(marker_of(&home), json!({ "format": 1, "migrated": ALL_MIGRATED }));
}
