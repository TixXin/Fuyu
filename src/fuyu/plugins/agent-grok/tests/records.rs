mod support;

use fuyu_contracts_agents::Status;
use fuyu_plugin::fake::Fake;
use fuyu_system_data::fs::FakeFs;
use serde_json::{Value, json};
use support::{FOLDER, World, fakes};

fn jsonl(records: &[Value]) -> String {
    records.iter().map(|record| format!("{record}\n")).collect()
}

fn session(fs: &FakeFs, id: &str, title: Option<&str>, events: &[Value], chat: &[Value]) {
    let dir = format!("{FOLDER}/sessions/proj/{id}");
    let mut meta = json!({ "info": { "id": id, "cwd": "C:/work/app" } });
    if let Some(title) = title {
        meta["generated_title"] = json!(title);
    }
    fs.put(&format!("{dir}/summary.json"), meta.to_string());
    fs.put(&format!("{dir}/events.jsonl"), jsonl(events));
    fs.put(&format!("{dir}/chat_history.jsonl"), jsonl(chat));
}

fn started(relation: &str) -> Value {
    json!({ "type": "turn_started", "ts": "2027-01-15T07:59:00.000Z", "session_relationship": relation })
}

#[test]
fn sessions_on_disk_are_listed_with_what_they_are_doing() {
    let (relay, fs) = fakes(None);
    let tool = json!({ "type": "tool_started", "ts": "2027-01-15T07:59:30.000Z", "tool_name": "read_file" });
    let typed = json!({ "type": "user", "content": [{ "type": "text", "text": "看看日志" }] });
    let added = json!({ "type": "user", "synthetic_reason": "context", "content": "别当成提示" });
    let call = json!({ "name": "read_file", "arguments": "{\"target_file\":\"a.log\"}" });
    let reply = json!({ "type": "assistant", "content": "我来看", "tool_calls": [call] });
    session(&fs, "a", Some("登录问题"), &[started("primary"), tool], &[typed, added, reply]);
    let world = World::on(relay, fs, Fake::new());
    let found = world.session("a");
    assert_eq!((found.title.as_str(), found.status.clone(), found.folder.as_str()), ("登录问题", Status::Working, "C:/work/app"), "{found:?}");
    assert_eq!(found.detail, "read_file a.log");
}

#[test]
fn a_session_without_a_name_is_named_after_its_first_prompt_and_sub_agents_are_left_out() {
    let (relay, fs) = fakes(None);
    let ended = json!({ "type": "turn_ended", "ts": "2027-01-15T07:59:40.000Z", "outcome": "completed" });
    let typed = |text: &str| json!({ "type": "user", "content": text });
    session(&fs, "a", None, &[started("primary"), ended.clone()], &[typed("第一句"), typed("第二句")]);
    session(&fs, "b", Some("子代理"), &[started("subagent"), ended], &[typed("帮忙")]);
    let world = World::on(relay, fs, Fake::new());
    let listed: Vec<(String, Status)> = world.sessions().into_iter().map(|one| (one.title, one.status)).collect();
    assert_eq!(listed, [("第一句".to_owned(), Status::Done)]);
}
