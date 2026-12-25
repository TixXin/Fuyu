mod support;

use fuyu_plugin::fake::Fake;
use serde_json::{Value, json};
use support::{FOLDER, World, fakes};

fn jsonl(records: &[Value]) -> String {
    records.iter().map(|record| format!("{record}\n")).collect()
}

fn message(role: &str, content: Value) -> Value {
    json!({ "type": "message", "timestamp": "2027-01-15T07:59:30.000Z", "message": { "role": role, "content": content } })
}

#[test]
fn sessions_on_disk_are_listed_with_what_they_are_doing() {
    let (relay, fs) = fakes(None);
    let call = json!({ "type": "tool_use", "name": "Read", "input": { "file_path": "a.log" } });
    let records = [
        json!({ "type": "session_start", "id": "a", "cwd": "C:/work/app", "title": "登录问题" }),
        message("user", json!("看看日志")),
        message("assistant", json!([{ "type": "text", "text": "我来看" }, call])),
    ];
    fs.put(&format!("{FOLDER}/sessions/-C-work-app/a.jsonl"), jsonl(&records));
    let empty = [json!({ "type": "session_start", "id": "b", "title": "没说过话" })];
    fs.put(&format!("{FOLDER}/sessions/-C-work-app/b.jsonl"), jsonl(&empty));
    let mut world = World::on(relay, fs, Fake::new());
    assert!(world.has("登录问题") && world.has("工作中") && world.has("app"), "{:?}", world.rows());
    assert!(world.has("Read a.log") && !world.has("没说过话"), "{:?}", world.rows());
    assert!(world.fake.banner("notice").is_none());
}
