mod support;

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
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.has("登录问题") && world.has("工作中") && world.has("app"), "{:?}", world.rows());
    assert!(world.has("view a.log"), "{:?}", world.rows());
    assert!(world.fake.banner("notice").is_none());
}

#[test]
fn a_session_nobody_typed_into_is_left_out_and_so_are_hidden_folders() {
    let (relay, fs) = fakes(None);
    session(&fs, "a", "cwd: C:/work/app\n", &[event("session.start", json!({}))]);
    session(&fs, ".trash", "summary: 删掉的\n", &[event("user.message", json!({ "content": "旧的" }))]);
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.shows("还没有会话"), "{:?}", world.rows());
}
