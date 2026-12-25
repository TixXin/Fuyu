use serde_json::{Value, json};

use super::{Plan, inspect, left, planned};
use crate::files::Found;

const PROGRAM: &str = "C:/fuyu/bin/fuyu.exe";

fn value(text: &str) -> Value {
    serde_json::from_str(text).unwrap()
}

fn flat() -> Plan {
    let bash = format!("'{PROGRAM}' relay status copilot");
    let powershell = r#"& "C:\fuyu\bin\fuyu.exe" relay status copilot"#.to_owned();
    Plan {
        nested: true,
        flat: true,
        defaults: vec![("version", json!(1))],
        program: PROGRAM.to_owned(),
        agent: "copilot",
        channels: &["status"],
        commands: vec![bash.clone(), powershell.clone()],
        wanted: vec![("sessionStart", json!({ "type": "command", "bash": bash, "powershell": powershell }))],
    }
}

fn top() -> Plan {
    let command = r#"if exist "C:\fuyu\bin\fuyu.exe" "C:\fuyu\bin\fuyu.exe" relay status droid"#.to_owned();
    let entry = json!({ "hooks": [{ "type": "command", "command": command }] });
    Plan {
        program: PROGRAM.to_owned(),
        agent: "droid",
        channels: &["status"],
        commands: vec![command],
        wanted: vec![("Stop", entry)],
        ..Plan::default()
    }
}

#[test]
fn entries_that_are_hooks_themselves_go_under_hooks_with_the_version() {
    let plan = flat();
    let written = planned("", &plan).unwrap().content;
    assert_eq!(value(&written), json!({ "version": 1, "hooks": { "sessionStart": [plan.wanted[0].1] } }));
    assert_eq!(inspect(&written, &plan), Found::Ours);
    let spots = left(&written, &plan).unwrap();
    assert_eq!(spots.len(), 2);
    assert!(spots.iter().all(|(under, _)| under == &["hooks"]));
}

#[test]
fn events_at_the_top_leave_the_other_keys_and_the_users_hooks() {
    let plan = top();
    let own = json!({ "matcher": "Bash", "hooks": [{ "type": "command", "command": "my-own" }] });
    let before = json!({ "$schema": "x", "Stop": [own] }).to_string();
    let written = planned(&before, &plan).unwrap().content;
    assert_eq!(value(&written), json!({ "$schema": "x", "Stop": [own, plan.wanted[0].1] }));
    assert_eq!(inspect(&written, &plan), Found::Ours);
    let spots = left(&written, &plan).unwrap();
    assert_eq!(spots, vec![(vec!["Stop".to_owned()], plan.commands[0].clone())]);
    assert_eq!(plan.cuts(), spots);
}

#[test]
fn a_plan_that_wants_nothing_only_takes_the_old_hooks_out() {
    let mut plan = flat();
    plan.wanted.clear();
    let old = json!({ "type": "command", "bash": "fuyu-agent-hook.sh" });
    let own = json!({ "type": "command", "bash": "my-own" });
    let before = json!({ "version": 1, "hooks": { "sessionStart": [old, own] } }).to_string();
    let done = planned(&before, &plan).unwrap();
    assert_eq!(value(&done.content), json!({ "version": 1, "hooks": { "sessionStart": [own] } }));
    assert_eq!(done.replaced.len(), 1);
    assert_eq!(value(&done.replaced[0].1), old);
    assert!(done.added.is_empty());
}

#[test]
fn only_a_command_makes_a_hook_old() {
    let noted = r#"{"hooks":{"Stop":[{"hooks":[{"command":"say done","why":"not fuyu-agent-status"}]}]}}"#;
    let plan = Plan { nested: true, ..Plan::default() };
    assert!(inspect(noted, &plan) == Found::Missing);
}
