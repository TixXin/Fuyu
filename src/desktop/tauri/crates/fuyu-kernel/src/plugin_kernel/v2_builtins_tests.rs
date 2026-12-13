use serde_json::{json, Map, Value};

use super::*;

const DEFAULT_OFF: [&str; 6] = ["cc-connect", "center-pattern", "claude-usage", "local-api", "session-ring", "ssh-tunnel"];

fn plan_for(migration: &Migration, grants: &Map<String, Value>) -> Option<Plan> {
    plan(migration, grants, DEFAULT_OFF.contains(&migration.v3))
}

fn grants_of(plugins: Value) -> Map<String, Value> {
    grants(&json!({ "plugins": plugins }).to_string())
}

fn timer() -> &'static Migration {
    &MIGRATIONS[0]
}

fn claude_usage() -> &'static Migration {
    MIGRATIONS.iter().find(|migration| migration.v3 == "claude-usage").unwrap()
}

fn cc_connect() -> &'static Migration {
    MIGRATIONS.iter().find(|migration| migration.v3 == "cc-connect").unwrap()
}

fn session_ring() -> &'static Migration {
    MIGRATIONS.iter().find(|migration| migration.v3 == "session-ring").unwrap()
}

fn local_api() -> &'static Migration {
    MIGRATIONS.iter().find(|migration| migration.v3 == "local-api").unwrap()
}

fn ssh_tunnel() -> &'static Migration {
    MIGRATIONS.iter().find(|migration| migration.v3 == "ssh-tunnel").unwrap()
}

fn center_pattern() -> &'static Migration {
    MIGRATIONS.iter().find(|migration| migration.v3 == "center-pattern").unwrap()
}

#[test]
fn the_timer_carries_its_switch_sound_and_shortcut() {
    let on = grants_of(json!({ "focusd.timer": { "enabled": true, "settings": { "sound": false }, "keybindings": { "new": "Ctrl+Shift+T" } } }));
    assert_eq!(plan_for(timer(), &on), Some(Plan { id: "timer", disable: false, config: vec![("sound", json!(false)), ("shortcut", json!("Ctrl+Shift+T"))] }));
    let off = grants_of(json!({ "focusd.timer": { "enabled": false } }));
    assert_eq!(plan_for(timer(), &off), Some(Plan { id: "timer", disable: true, config: vec![] }));
    let cleared = grants_of(json!({ "focusd.timer": { "enabled": true, "keybindings": { "new": "" } } }));
    assert_eq!(plan_for(timer(), &cleared).unwrap().config, vec![("shortcut", json!(""))]);
    assert_eq!(plan_for(timer(), &grants_of(json!({ "focusd.local-api": { "enabled": true } }))), None);
    assert!(grants("not json").is_empty());
}

#[test]
fn the_usage_rings_carry_their_switch_and_settings() {
    let on = grants_of(json!({ "focusd.claude-usage": { "enabled": true, "settings": { "codex": true, "claudeCode": false, "show": "remaining", "askAnthropic": true, "proxy": "http://127.0.0.1:7890", "intervalMinutes": 15, "glm": "yes", "other": 1 } } }));
    assert_eq!(
        plan_for(claude_usage(), &on),
        Some(Plan {
            id: "claude-usage",
            disable: false,
            config: vec![("claudeCode", json!(false)), ("codex", json!(true)), ("askAnthropic", json!(true)), ("show", json!("remaining")), ("proxy", json!("http://127.0.0.1:7890")), ("intervalMinutes", json!(15))],
        })
    );
    let off = grants_of(json!({ "focusd.claude-usage": { "enabled": false, "settings": { "kimi": true } } }));
    assert_eq!(plan_for(claude_usage(), &off), Some(Plan { id: "claude-usage", disable: true, config: vec![("kimi", json!(true))] }));
}

#[test]
fn the_usage_rings_stay_off_when_they_were_never_switched_on() {
    let none = grants_of(json!({ "focusd.timer": { "enabled": true } }));
    assert_eq!(plan_for(claude_usage(), &none), Some(Plan { id: "claude-usage", disable: true, config: vec![] }));
    assert_eq!(plan_for(timer(), &grants_of(json!({}))), None);
}

#[test]
fn cc_connect_carries_its_switch_program_and_runner() {
    let on = grants_of(json!({ "focusd.cc-connect": { "enabled": true, "settings": { "path": "D:\\tools\\cc-connect.exe", "run": true, "other": 1 } } }));
    assert_eq!(plan_for(cc_connect(), &on), Some(Plan { id: "cc-connect", disable: false, config: vec![("path", json!("D:\\tools\\cc-connect.exe")), ("run", json!(true))] }));
    let blank = grants_of(json!({ "focusd.cc-connect": { "enabled": false, "settings": { "path": "  ", "run": "yes" } } }));
    assert_eq!(plan_for(cc_connect(), &blank), Some(Plan { id: "cc-connect", disable: true, config: vec![] }));
    assert_eq!(plan_for(cc_connect(), &grants_of(json!({}))), Some(Plan { id: "cc-connect", disable: true, config: vec![] }));
}

#[test]
fn the_session_ring_carries_its_switch_style_and_count() {
    let on = grants_of(json!({ "focusd.session-ring": { "enabled": true, "settings": { "style": "signal", "showCount": false, "other": 1 } } }));
    assert_eq!(plan_for(session_ring(), &on), Some(Plan { id: "session-ring", disable: false, config: vec![("style", json!("signal")), ("showCount", json!(false))] }));
    let odd = grants_of(json!({ "focusd.session-ring": { "enabled": false, "settings": { "style": 3, "showCount": "no" } } }));
    assert_eq!(plan_for(session_ring(), &odd), Some(Plan { id: "session-ring", disable: true, config: vec![] }));
    assert_eq!(plan_for(session_ring(), &grants_of(json!({}))), Some(Plan { id: "session-ring", disable: true, config: vec![] }));
}

#[test]
fn the_local_api_carries_its_switch_and_allow_write() {
    let on = grants_of(json!({ "focusd.local-api": { "enabled": true, "settings": { "allowWrite": true, "other": 1 } } }));
    assert_eq!(plan_for(local_api(), &on), Some(Plan { id: "local-api", disable: false, config: vec![("allowWrite", json!(true))] }));
    let odd = grants_of(json!({ "focusd.local-api": { "enabled": true, "settings": { "allowWrite": "yes" } } }));
    assert_eq!(plan_for(local_api(), &odd).unwrap().config, vec![]);
    assert_eq!(plan_for(local_api(), &Map::new()), Some(Plan { id: "local-api", disable: true, config: vec![] }));
}

#[test]
fn a_local_api_switched_on_before_the_v2_plugins_is_carried_from_local_api_json() {
    let old = with_old_local_api(Map::new(), Some(r#"{ "enabled": true, "allowWrite": true, "port": 39271, "token": "x" }"#));
    assert_eq!(plan_for(local_api(), &old), Some(Plan { id: "local-api", disable: false, config: vec![("allowWrite", json!(true))] }));
    let read_only = with_old_local_api(Map::new(), Some(r#"{ "enabled": false, "allowWrite": true }"#));
    assert_eq!(plan_for(local_api(), &read_only), Some(Plan { id: "local-api", disable: true, config: vec![("allowWrite", json!(true))] }));
    assert!(with_old_local_api(Map::new(), Some(r#"{ "enabled": false, "allowWrite": false }"#)).is_empty());
    assert!(with_old_local_api(Map::new(), Some("not json")).is_empty());
    let granted = grants_of(json!({ "focusd.local-api": { "enabled": false } }));
    assert_eq!(with_old_local_api(granted.clone(), Some(r#"{ "enabled": true }"#)), granted);
}

#[test]
fn the_ssh_tunnel_carries_its_switch_and_local_proxy() {
    let on = grants_of(json!({ "focusd.ssh-proxy-tunnel": { "enabled": true, "settings": { "localProxy": "custom", "customPort": 8118, "other": 1 } } }));
    assert_eq!(plan_for(ssh_tunnel(), &on), Some(Plan { id: "ssh-tunnel", disable: false, config: vec![("localProxy", json!("custom")), ("customPort", json!(8118))] }));
    let odd = grants_of(json!({ "focusd.ssh-proxy-tunnel": { "enabled": false, "settings": { "localProxy": 3, "customPort": "8118" } } }));
    assert_eq!(plan_for(ssh_tunnel(), &odd), Some(Plan { id: "ssh-tunnel", disable: true, config: vec![] }));
    assert_eq!(plan_for(ssh_tunnel(), &Map::new()), Some(Plan { id: "ssh-tunnel", disable: true, config: vec![] }));
}

#[test]
fn the_center_pattern_carries_its_switch_pattern_pet_and_size() {
    let on = grants_of(json!({ "focusd.center-pattern": { "enabled": true, "settings": { "pattern": "pet", "pet": "noir", "size": 20, "other": 1 } } }));
    assert_eq!(
        plan_for(center_pattern(), &on),
        Some(Plan { id: "center-pattern", disable: false, config: vec![("pattern", json!("pet")), ("pet", json!("noir")), ("size", json!(20))] })
    );
    let odd = grants_of(json!({ "focusd.center-pattern": { "enabled": false, "settings": { "pattern": 1, "pet": true, "size": "20" } } }));
    assert_eq!(plan_for(center_pattern(), &odd), Some(Plan { id: "center-pattern", disable: true, config: vec![] }));
    assert_eq!(plan_for(center_pattern(), &Map::new()), Some(Plan { id: "center-pattern", disable: true, config: vec![] }));
}
