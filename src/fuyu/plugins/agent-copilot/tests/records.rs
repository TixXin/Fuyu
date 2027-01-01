mod support;

use fuyu_contracts_agents::Status;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::FakeFs;
use serde_json::{Value, json};
use support::{FOLDER, World, fakes};

fn session(fs: &FakeFs, id: &str, workspace: &str, events: &[Value]) {
    let dir = format!("{FOLDER}/session-state/{id}");
    fs.put(&format!("{dir}/workspace.yaml"), workspace);
    let text: String = events.iter().map(|event| format!("{event}\n")).collect();
    fs.put(&format!("{dir}/events.jsonl"), text);
}

fn event(kind: &str, data: Value) -> Value {
    json!({ "type": kind, "timestamp": "2027-01-15T07:59:30.000Z", "data": data })
}

#[test]
fn sessions_on_disk_are_listed_with_what_they_are_doing() {
    let (relay, fs) = fakes(None);
    let call = json!({ "name": "view", "arguments": { "path": "a.log" } });
    let mut helper = event("session.error", json!({ "parentToolCallId": "t1" }));
    helper["timestamp"] = json!("2027-01-15T07:59:50.000Z");
    let events = [
        event("user.message", json!({ "content": "看看日志" })),
        event("assistant.message", json!({ "content": "我来看", "toolRequests": [call] })),
        helper,
    ];
    session(&fs, "a", "cwd: 'C:/work/app'\nsummary: \"登录问题\"\n", &events);
    let world = World::on(relay, fs, Fake::new());
    let found = world.session("a");
    assert_eq!((found.title.as_str(), found.status.clone(), found.folder.as_str()), ("登录问题", Status::Working, "C:/work/app"), "{found:?}");
    assert_eq!(found.detail, "view a.log");
}

#[test]
fn a_session_nobody_typed_into_is_left_out_and_so_are_hidden_folders() {
    let (relay, fs) = fakes(None);
    session(&fs, "a", "cwd: C:/work/app\n", &[event("session.start", json!({}))]);
    session(&fs, ".trash", "summary: 删掉的\n", &[event("user.message", json!({ "content": "旧的" }))]);
    let world = World::on(relay, fs, Fake::new());
    assert!(world.sessions().is_empty(), "{:?}", world.sessions());
}
