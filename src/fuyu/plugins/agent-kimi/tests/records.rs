mod support;

use serde_json::{Value, json};
use support::{CONFIG, FOLDER, NOW, World, ended, fakes, prompt, record};

fn state(title: &str) -> Value {
    json!({ "title": title, "titleKind": "generated", "lastPrompt": "看看日志", "updatedAt": "2027-01-15T07:59:00.000Z" })
}

fn reading() -> Value {
    let call = json!({ "name": "Read", "arguments": "{\"file_path\":\"a.log\"}" });
    let message = json!({ "role": "assistant", "content": [{ "type": "text", "text": "我来看" }], "toolCalls": [call] });
    json!({ "type": "context.append_message", "agentId": "main", "time": NOW - 30_000, "message": message })
}

#[test]
fn sessions_on_disk_are_listed_with_what_they_are_doing() {
    let (relay, fs) = fakes(None);
    let mut helper = ended(1_000, "completed");
    helper["agentId"] = json!("helper");
    record(&fs, "session_a", state("登录问题"), &[prompt(60_000, "看看日志"), reading(), helper]);
    let index = json!({ "sessionId": "session_a", "sessionDir": "C:\\home\\.kimi-code\\sessions\\ws\\session_a", "workDir": "C:/work/app" });
    fs.put(&format!("{FOLDER}/session_index.jsonl"), format!("{index}\nnot json\n"));
    let mut world = World::on(relay, fs, None);
    assert!(world.has("登录问题") && world.has("工作中") && world.has("app"), "{:?}", world.rows());
    assert!(world.has("Read a.log"), "{:?}", world.rows());
    assert_eq!(world.strip(), "Kimi Code 工作中 1");
    assert!(world.fake.banner("notice").is_none());
}

#[test]
fn archived_child_and_old_sessions_are_left_out() {
    let (relay, fs) = fakes(None);
    let mut archived = state("归档的");
    archived["archived"] = json!(true);
    record(&fs, "session_a", archived, &[]);
    let mut child = state("子会话");
    child["custom"] = json!({ "child_session_kind": "child" });
    record(&fs, "session_b", child, &[]);
    let mut old = state("前天的");
    old["updatedAt"] = json!(NOW - 48 * 3_600_000);
    record(&fs, "session_c", old, &[]);
    let mut world = World::on(relay, fs, None);
    assert!(world.shows("还没有会话"), "{:?}", world.texts());
}

#[test]
fn a_change_on_disk_is_read_again_after_a_moment() {
    let (relay, fs) = fakes(None);
    record(&fs, "session_a", state("登录问题"), &[prompt(60_000, "看看日志"), ended(50_000, "completed")]);
    let mut world = World::on(relay, fs, None);
    assert!(world.has("做完了") && world.strip().is_empty(), "{:?}", world.rows());
    let again = [prompt(60_000, "看看日志"), ended(50_000, "completed"), prompt(1_000, "再看")];
    record(&world.fs, "session_a", state("登录问题"), &again);
    assert_eq!(world.disk_changed(), 1);
    assert_eq!(world.timer.waits(), [2_000]);
    assert_eq!(world.strip(), "Kimi Code 工作中 1");
}

#[test]
fn what_a_hook_said_later_is_not_overwritten_by_the_record() {
    let (relay, fs) = fakes(None);
    record(&fs, "session_a", state("登录问题"), &[prompt(60_000, "看看日志")]);
    let mut world = World::on(relay, fs, None);
    world.says_of("session_a", "Stop", json!({}));
    assert!(world.has("做完了"));
    record(&world.fs, "session_a", state("登录问题"), &[prompt(60_000, "看看日志"), reading()]);
    assert_eq!(world.disk_changed(), 1);
    assert!(world.has("做完了") && world.strip().is_empty(), "{:?}", world.rows());
}

#[test]
fn cleared_sessions_stay_cleared_after_a_restart() {
    let (relay, fs) = fakes(None);
    record(&fs, "session_a", state("登录问题"), &[prompt(60_000, "看看日志"), ended(50_000, "completed")]);
    let mut world = World::on(relay.clone(), fs.clone(), None);
    world.says_of("session_a", "SessionEnd", json!({ "reason": "exit" }));
    world.click("清掉已结束的");
    assert!(world.shows("还没有会话"));
    let state = world.fake.stop();
    let mut world = World::on(relay, fs, Some(state));
    assert!(world.shows("还没有会话"), "{:?}", world.rows());
}

#[test]
fn without_records_nothing_is_watched() {
    let mut world = World::new(Some("default_model = \"k2\"\n"));
    assert!(world.shows("还没有会话"));
    assert_eq!(world.disk_changed(), 0);
    assert!(world.fs.file(CONFIG).is_some());
}
