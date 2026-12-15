use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::json;

use super::{load, read, resolve, save, Switch, Switches, SWITCHES_FILE};
use crate::builtins::Builtin;

const FIXTURE: &str = include_str!("../../../../../../../packages/plugin-base/test/fixtures/switch-recovery.json");

#[derive(Deserialize)]
struct Fixture {
    catalog: Vec<Builtin>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    text: String,
    known: Option<Switches>,
    intact: bool,
    guessed: bool,
    expect: BTreeMap<String, Switch>,
}

#[test]
fn every_shared_case_settles_the_way_the_plugin_host_settles_it() {
    let fixture: Fixture = serde_json::from_str(FIXTURE).unwrap();
    for case in fixture.cases {
        let reading = read(&case.text);
        assert_eq!(reading.intact, case.intact, "{}", case.name);
        let resolved = resolve(&fixture.catalog, &reading, &case.known.unwrap_or_default());
        assert_eq!(resolved.switches, case.expect, "{}", case.name);
        assert_eq!(resolved.guessed, case.guessed, "{}", case.name);
    }
}

#[test]
fn only_switches_and_numbers_are_saved_for_later() {
    let dir = std::env::temp_dir().join(format!("fuyu-switches-{}", std::process::id()));
    let file = dir.join(SWITCHES_FILE);
    assert!(load(&file).is_empty());
    let config = json!({ "sound": false, "size": 3, "shortcut": "Ctrl+J", "apps": "[private]" }).as_object().cloned().unwrap();
    save(&file, &Switches::from([("timer".into(), Switch { enabled: false, config })])).unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("Ctrl") && !text.contains("private"), "{text}");
    let back = load(&file);
    assert!(!back["timer"].enabled);
    assert_eq!(serde_json::Value::Object(back["timer"].config.clone()), json!({ "sound": false, "size": 3 }));
    std::fs::write(&file, "{ \"version\": 9 }").unwrap();
    assert!(load(&file).is_empty());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn corrupt_file_without_saved_entries_for_new_builtins_keeps_all_five_enabled() {
    const NEW_IDS: [&str; 5] = [
        "desktop-widgets",
        "daily-widgets",
        "system-widgets",
        "peripheral-battery",
        "sync",
    ];
    let catalog = crate::builtins::catalog();
    let known: Switches = catalog
        .iter()
        .filter(|plugin| !NEW_IDS.contains(&plugin.id.as_str()))
        .map(|plugin| (plugin.id.clone(), Switch { enabled: true, config: Default::default() }))
        .collect();
    let reading = read("not: [a list\n");
    assert!(!reading.intact && !reading.certain);
    let resolved = resolve(&catalog, &reading, &known);
    assert!(resolved.guessed);
    for id in NEW_IDS {
        assert!(
            resolved.switches.get(id).is_some_and(|switch| switch.enabled),
            "{id} should default to enabled when plugins.yml is unreadable and missing from saved switches"
        );
    }
}
