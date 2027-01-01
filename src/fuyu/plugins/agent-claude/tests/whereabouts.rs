mod support;

use std::collections::BTreeMap;

use fuyu_contracts_agents::{Session, Status, jump::Proc};
use fuyu_system_base::timer::{Due, TimerV1};
use fuyu_system_relay::{Ancestor, RelayV1, Told};
use serde_json::{Value, json};
use support::{World, tool};

const HOUR_MS: u64 = 3_600_000;
const ORCA: [(&str, &str); 1] = [("ORCA_PANE_KEY", "tab:pane")];

fn hook(world: &mut World, event: &str, extra: Value, env: &[(&str, &str)], above: &[(u32, &str)]) {
    let mut body = json!({ "session_id": "s", "hook_event_name": event, "cwd": "C:/work/app" });
    body.as_object_mut().expect("body").extend(extra.as_object().expect("extra").clone());
    let env: BTreeMap<String, String> = env.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect();
    let above = above.iter().map(|(pid, name)| Ancestor::new().with_pid(*pid).with_name((*name).to_owned()).with_started(Some(1)));
    let told = Told::new()
        .with_channel("status".to_owned())
        .with_args(vec!["claudeCode".to_owned()])
        .with_body(body.to_string())
        .with_arrived_ms(1)
        .with_env(env)
        .with_ancestors(above.collect());
    assert_eq!(world.fake.emit(RelayV1::told(), &told), 1);
}

fn session(world: &World) -> Session {
    let saved = world.fake.saved().expect("state")["sessions"].clone();
    let sessions: Vec<Session> = serde_json::from_value(saved).expect("sessions");
    sessions.into_iter().find(|one| one.id == "s").expect("session")
}

fn ring(world: &mut World) {
    let due = Due::new("stale".to_owned(), 1, 0, 0).with_missed(false);
    assert_eq!(world.fake.emit(TimerV1::due(), &due), 1);
}

#[test]
fn a_session_keeps_where_it_runs_and_its_turn() {
    let mut world = World::new(None);
    let env = [("ORCA_PANE_KEY", "tab:pane"), ("TERM_PROGRAM", "vscode"), ("CLAUDE_PROJECT_DIR", "C:/work")];
    let prompt = json!({ "prompt": "修一下登录\n细节" });
    hook(&mut world, "UserPromptSubmit", prompt, &env, &[(10, "claude.exe"), (9, "Code.exe")]);
    let first = session(&world);
    assert_eq!((first.agent.as_str(), first.last_prompt.as_str()), ("claudeCode", "修一下登录"));
    assert!(first.turn_ms > 0 && first.turn_ms == first.updated_ms && !first.remote && !first.stale);
    let wanted = [(10, "claude.exe"), (9, "Code.exe")].map(|(pid, name)| Proc::new().with_pid(pid).with_name(name.to_owned()).with_started(Some(1)));
    assert_eq!(first.host.processes, wanted);
    let kept: Vec<&str> = first.host.env.keys().map(String::as_str).collect();
    assert_eq!(kept, ["ORCA_PANE_KEY", "TERM_PROGRAM"]);
    world.fake.pass(1000);
    let reply = json!({ "last_assistant_message": "\n改好了，token sk-abcdefghij1234567890\n下面是细节" });
    hook(&mut world, "Stop", reply, &[], &[]);
    let after = session(&world);
    assert_eq!(after.last_reply, "改好了，token [REDACTED]");
    assert_eq!((after.host, after.turn_ms), (first.host, first.turn_ms));
}

#[test]
fn a_wait_left_in_orca_for_an_hour_no_longer_counts() {
    let mut world = World::new(None);
    hook(&mut world, "Notification", json!({ "message": "needs you" }), &ORCA, &[]);
    let at = session(&world).updated_ms + HOUR_MS;
    let armed = world.fake.calls().iter().find(|call| call.service == "timer/v1" && call.method == "at").expect("timer");
    assert_eq!((armed.method.as_str(), armed.body["atMs"].as_u64()), ("at", Some(at)));
    world.fake.pass(HOUR_MS - 1);
    ring(&mut world);
    assert!(!session(&world).stale);
    world.fake.pass(1);
    ring(&mut world);
    let left = session(&world);
    assert!(left.stale && left.status == Status::Waiting, "{left:?}");
    hook(&mut world, "UserPromptSubmit", json!({ "prompt": "来了" }), &ORCA, &[]);
    assert!(!session(&world).stale);
}

#[test]
fn a_wait_outside_orca_or_with_a_card_stays_at_work() {
    let mut plain = World::new(None);
    hook(&mut plain, "Notification", json!({ "message": "needs you" }), &[("WT_SESSION", "1")], &[]);
    plain.fake.pass(2 * HOUR_MS);
    ring(&mut plain);
    assert!(!session(&plain).stale);
    let mut carded = World::new(None);
    carded.ask("1", "approval", tool("s", "PermissionRequest", "Bash", json!({ "command": "ls" })));
    hook(&mut carded, "PreToolUse", json!({ "tool_name": "Read", "agent_id": "a" }), &ORCA, &[]);
    carded.fake.pass(2 * HOUR_MS);
    ring(&mut carded);
    let waiting = session(&carded);
    assert!(!waiting.stale && waiting.status == Status::Waiting, "{waiting:?}");
}

fn record(world: &World, folder: &str, name: &str, cli: &str) {
    let text = json!({ "sessionId": name, "cliSessionId": cli, "title": "t" }).to_string();
    world.fs.put(&format!("{folder}/claude-code-sessions/org/account/{name}.json"), text);
}

#[test]
fn a_session_of_the_desktop_app_gets_its_link() {
    let folders = [
        "C:/home/AppData/Roaming/Claude",
        "C:/home/AppData/Local/Packages/Claude_abc/LocalCache/Roaming/Claude",
        "C:/home/AppData/Local/Claude-Data/claude_moved",
    ];
    for folder in folders {
        let mut world = World::new(None);
        record(&world, folder, "local_other", "another");
        record(&world, folder, "local_abc-1", "s");
        world.says("UserPromptSubmit", json!({ "prompt": "做" }));
        assert_eq!(session(&world).link, "claude://claude.ai/epitaxy/local_abc-1", "{folder}");
    }
}

#[test]
fn a_session_of_a_terminal_gets_no_link_until_the_app_knows_it() {
    let mut world = World::new(None);
    record(&world, "C:/home/AppData/Roaming/Claude", "local_other", "another");
    world.says("UserPromptSubmit", json!({ "prompt": "做" }));
    assert_eq!(session(&world).link, "");
    record(&world, "C:/home/AppData/Roaming/Claude", "local_new", "s");
    world.says("Stop", json!({}));
    assert_eq!(session(&world).link, "claude://claude.ai/epitaxy/local_new");
}

fn spawned_record(world: &World, folder: &str, file: &str, local_id: &str, cli: &str, parent_local: Option<&str>) {
    let mut value = json!({ "sessionId": local_id, "cliSessionId": cli, "title": "t" });
    if let Some(parent) = parent_local {
        value["spawnedFrom"] = json!({ "sessionId": parent, "sideSession": true });
    }
    world.fs.put(&format!("{folder}/claude-code-sessions/org/account/{file}.json"), value.to_string());
}

fn session_of(world: &World, id: &str) -> Session {
    let saved = world.fake.saved().expect("state")["sessions"].clone();
    let sessions: Vec<Session> = serde_json::from_value(saved).expect("sessions");
    sessions.into_iter().find(|one| one.id == id).expect("session")
}

#[test]
fn a_spawned_desktop_session_reports_its_parent_session_id() {
    let roaming = "C:/home/AppData/Roaming/Claude";
    let msix = "C:/home/AppData/Local/Packages/Claude_abc/LocalCache/Roaming/Claude";
    let moved = "C:/home/AppData/Local/Claude-Data/claude_moved";
    let mut world = World::new(None);
    spawned_record(&world, roaming, "local_1", "local_root", "cli-root", None);
    world.fake.pass(2 * HOUR_MS);
    spawned_record(&world, msix, "local_child", "local_child", "cli-child", Some("local_root"));
    spawned_record(&world, moved, "local_grand", "local_grand", "cli-grand", Some("local_child"));
    spawned_record(&world, roaming, "local_orphan", "local_orphan", "cli-orphan", Some("local_gone"));
    spawned_record(&world, roaming, "local_self", "local_self", "cli-self", Some("local_self"));

    for id in ["cli-root", "cli-child", "cli-grand", "cli-orphan", "cli-self"] {
        world.told(json!({ "session_id": id, "hook_event_name": "UserPromptSubmit", "cwd": "C:/work/app", "prompt": "做" }));
    }

    assert_eq!(session_of(&world, "cli-root").parent_id, "");
    let child = session_of(&world, "cli-child");
    assert_eq!(child.link, "claude://claude.ai/epitaxy/local_child");
    assert_eq!(child.parent_id, "cli-root");
    assert_eq!(session_of(&world, "cli-grand").parent_id, "cli-child");
    let orphan = session_of(&world, "cli-orphan");
    assert_eq!(orphan.link, "claude://claude.ai/epitaxy/local_orphan");
    assert_eq!(orphan.parent_id, "");
    assert_eq!(session_of(&world, "cli-self").parent_id, "");
}
