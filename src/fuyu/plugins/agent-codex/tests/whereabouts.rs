mod support;

use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, Status, harness::Hooks};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_relay::{Ancestor, RelayV1, Told};
use serde_json::{Value, json};
use support::{World, request};

const HOUR_MS: u64 = 3_600_000;

fn hook(world: &mut World, event: &str, extra: Value, env: &[(&str, &str)]) {
    let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
    body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
    let env: BTreeMap<String, String> = env.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let told = Told::new()
        .with_channel("status".to_owned())
        .with_args(vec!["codex".to_owned()])
        .with_body(body.to_string())
        .with_arrived_ms(1)
        .with_env(env)
        .with_ancestors(vec![Ancestor::new().with_pid(7).with_name("codex.exe".to_owned()).with_started(None)]);
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
}

fn session(world: &World) -> Session {
    let saved = world.fake.saved().expect("state")["sessions"].clone();
    let sessions: Vec<Session> = serde_json::from_value(saved).expect("sessions");
    sessions.into_iter().find(|one| one.id == "s").expect("session")
}

#[test]
fn a_session_keeps_where_it_runs_and_has_no_link() {
    let mut world = World::new(None);
    hook(&mut world, "UserPromptSubmit", json!({ "prompt": "走" }), &[("WEZTERM_PANE", "3"), ("CODEX_HOME", "")]);
    let found = session(&world);
    assert_eq!((found.agent.as_str(), found.last_prompt.as_str(), found.link.as_str()), ("codex", "走", ""));
    assert_eq!(found.host.processes[0].name, "codex.exe");
    assert_eq!(found.host.env.keys().collect::<Vec<_>>(), ["WEZTERM_PANE"]);
    assert!(found.turn_ms > 0);
}

#[test]
fn a_waiting_card_never_counts_as_left_behind() {
    let mut world = World::new(None);
    let orca = [("ORCA_TERMINAL_HANDLE", "h")];
    hook(&mut world, "UserPromptSubmit", json!({ "prompt": "走" }), &orca);
    world.ask("1", request("Bash", json!({ "command": "ls" })));
    hook(&mut world, "PreToolUse", json!({ "tool_name": "Read", "agent_id": "a" }), &orca);
    world.fake.pass(2 * HOUR_MS);
    let due = Due::new("stale".to_owned(), 1, 0, 0).with_missed(false);
    assert_eq!(world.fake.emit(TimerV1::due(), &due), 1);
    let waiting = session(&world);
    assert!(!waiting.stale && waiting.status == Status::Waiting, "{waiting:?}");
}

#[test]
fn a_moved_codex_folder_is_read_from_the_hooks() {
    let mut world = World::new(None);
    hook(&mut world, "SessionStart", json!({ "source": "startup" }), &[("CODEX_HOME", "D:\\moved")]);
    world.install();
    let written = world.fs.file("D:/moved/config.toml").expect("written where Codex looks");
    assert!(String::from_utf8(written).expect("utf-8").contains("relay approval codex"));
    assert!(world.fs.file(support::CONFIG).is_none());
}

#[test]
fn a_one_off_codex_folder_from_a_hook_does_not_stick_after_it_is_gone() {
    let mut world = World::new(None);
    world.install();
    assert_eq!(world.hooks(), Hooks::Ours);
    hook(&mut world, "SessionStart", json!({ "source": "startup" }), &[("CODEX_HOME", "relative-codex")]);
    assert_eq!(world.hooks(), Hooks::Ours);
    hook(&mut world, "SessionStart", json!({ "source": "startup" }), &[("CODEX_HOME", "D:\\temp-once")]);
    assert_eq!(world.hooks(), Hooks::Missing);
    let saved = world.fake.stop();
    let restarted = World::on(world.relay.clone(), world.fs.clone(), Some(saved));
    assert!(restarted.fs.file("D:/temp-once/config.toml").is_none());
    let mut world = restarted;
    hook(&mut world, "SessionStart", json!({ "source": "startup" }), &[]);
    assert_eq!(world.hooks(), Hooks::Ours);
}
