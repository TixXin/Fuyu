mod support;

use fuyu_contracts_agents::Status;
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
    let world = World::on(relay, fs, Fake::new());
    let listed: Vec<String> = world.sessions().into_iter().map(|one| one.id).collect();
    assert_eq!(listed, ["a"]);
    let found = world.session("a");
    assert_eq!((found.title.as_str(), found.status.clone(), found.folder.as_str()), ("登录问题", Status::Working, "C:/work/app"), "{found:?}");
    assert_eq!(found.detail, "Read a.log");
}
