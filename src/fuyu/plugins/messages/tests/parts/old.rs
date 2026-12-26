use fuyu_contracts_messages::Source;
use serde_json::{Value, json};

use super::rig::{Rig, START, System, build, notice, rig};

const FILE: &str = "C:/old/plugins-v3/plugins.yml";
const SWITCHES: &str = "# mine
- id: plugin-kernel
- id: \"@fuyu/weather\"
  source: market
- id: messages
  config:
    qq: false
    discord: true
    line: true # work
    mail: true
    telegramAutoClear: false
    otpCopy: false
    layout: board
- id: app-notices
  disabled: false
  config:
    apps: \"[{\\\"id\\\":\\\"Slack.App\\\",\\\"name\\\":\\\"Slack\\\"},{\\\"id\\\":\\\"slack.app\\\"},{\\\"id\\\":\\\"QQ\\\"},{\\\"id\\\":\\\"Bare.App\\\"},7]\"
";

fn system(text: &str) -> System {
    let system = System::default();
    system.legacy.set_home("C:\\old");
    if !text.is_empty() {
        system.fs.put(FILE, text);
    }
    system
}

fn upgraded(text: &str) -> Rig {
    build(system(text), |fake| fake)
}

fn carried(rig: &Rig) -> Value {
    json!(rig.system.legacy.carried())
}

fn from_apps(rig: &Rig) -> Vec<Source> {
    let mut sources = rig.fake.plugin().sources();
    sources.retain(|source| source.id.starts_with("app:"));
    sources
}

#[test]
fn old_switches_and_picked_apps_come_along_once() {
    let mut rig = upgraded(&SWITCHES.replace('\n', "\r\n"));
    let wanted = json!({ "qq": false, "discord": true, "line": true, "autoClear": false, "otpCopy": false, "layout": "reader" });
    assert_eq!(carried(&rig), wanted);
    let names: Vec<_> = from_apps(&rig).into_iter().map(|app| app.name).collect();
    assert_eq!(names, ["Slack", "Bare.App"]);
    rig.there(&[]);
    rig.there(&[notice(1, "Slack.App", START, &["Ann", "hi"])]);
    assert_eq!(rig.bodies(), ["hi"]);
    let state = rig.fake.stop();
    assert_eq!(state["imported"], json!(true));

    let later = build(system(SWITCHES), |fake| {
        fake.state(json!({ "imported": true }))
    });
    assert_eq!(carried(&later), json!({}));
    assert!(from_apps(&later).is_empty());
}

#[test]
fn choices_made_here_win_over_old_ones() {
    let system = system(SWITCHES);
    system.legacy.choose("qq");
    let state = json!({ "picked": [{ "id": "SLACK.app", "name": "Mine" }] });
    let rig = build(system, |fake| fake.state(state));
    assert_eq!(carried(&rig).get("qq"), None);
    let names: Vec<_> = from_apps(&rig).into_iter().map(|app| app.name).collect();
    assert_eq!(names, ["Mine", "Bare.App"]);
}

#[test]
fn apps_of_a_feature_that_was_off_are_left_behind() {
    for text in [
        SWITCHES.replace("  disabled: false\n", ""),
        SWITCHES.replace("disabled: false", "disabled: true"),
    ] {
        assert!(from_apps(&upgraded(&text)).is_empty());
    }
}

#[test]
fn at_most_fifty_old_apps_come_along() {
    let apps: Vec<Value> = (0..80)
        .map(|at| json!({ "id": format!("App.{at}"), "name": "x" }))
        .collect();
    let apps = serde_json::to_string(&json!(apps).to_string()).unwrap();
    let text = format!("- id: app-notices\n  disabled: false\n  config:\n    apps: {apps}\n");
    assert_eq!(from_apps(&upgraded(&text)).len(), 50);
}

#[test]
fn older_versions_kept_the_first_two_switches_elsewhere() {
    let system = system("- id: messages\n  config:\n    wechat: true\n    layout: 'inbox'\n");
    system.legacy.put("fuyu-qq-notifications-enabled", "false");
    system
        .legacy
        .put("fuyu-wechat-reminders-enabled", "false");
    system.legacy.put("fuyu-wechat-auto-clear", "false");
    system
        .legacy
        .put("fuyu-settings", r#"{"autoTuckHoldMessages":false,"glass":1}"#);
    let rig = build(system, |fake| fake);
    let wanted = json!({ "qq": false, "wechat": true, "autoClear": false, "layout": "inbox", "autoTuckHoldMessages": false });
    assert_eq!(carried(&rig), wanted);
}

#[test]
fn damaged_or_missing_old_files_change_nothing() {
    let long = format!("- id: messages\n  config:\n    qq: false\n#{}\n", "x".repeat(1 << 20));
    for text in [
        "",
        "[]\n",
        "{ messages: { qq: false } }",
        "- id: messages\n  config: {}\n",
        "- id: messages\n  config:\n    qq: [\n    layout:\n    otpCopy: 3\n",
        "- id: app-notices\n  disabled: false\n  config:\n    apps: \"[{\"\n",
        &long,
    ] {
        let mut rig = upgraded(text);
        assert_eq!(carried(&rig), json!({}), "{text:.60}");
        assert!(from_apps(&rig).is_empty());
        assert_eq!(rig.fake.stop()["imported"], json!(true));
    }
}

#[test]
fn nothing_is_marked_as_brought_over_when_there_was_nothing_or_it_could_not_be_read() {
    let mut fresh = rig();
    assert_eq!(fresh.fake.stop().get("imported"), None);
    let half = system(SWITCHES);
    half.legacy.set_incomplete(true);
    let mut half = build(half, |fake| fake);
    assert_eq!(carried(&half), json!({}));
    assert_eq!(half.fake.stop().get("imported"), None);
}
