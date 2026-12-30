mod support;

use fuyu_contracts_agents::Status;
use fuyu_plugin::fake::Fake;
use serde_json::json;
use support::{World, fakes};

#[test]
fn hooks_make_sessions_named_after_their_agent() {
    let mut world = World::new(&[]);
    world.says("codebuddy", "UserPromptSubmit", json!({ "prompt": "修一下登录" }));
    let session = world.session("codebuddy");
    assert_eq!((session.agent.as_str(), session.title.as_str()), ("codebuddy", "修一下登录"));
    assert!(world.about().agents.iter().any(|one| one.agent == "codebuddy" && one.name == "CodeBuddy"));
    world.says("codebuddy", "Stop", json!({}));
    assert_eq!(world.session("codebuddy").status, Status::Done);
}

#[test]
fn sessions_are_read_from_each_kind_of_record_without_hooks() {
    let claude = concat!(
        r#"{"timestamp":1800000000000,"type":"user","cwd":"C:/work/one","message":{"role":"user","content":"改样式"}}"#,
        "\n",
        r#"{"timestamp":1800000000000,"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"改好了"}]}}"#,
    );
    let buddy = concat!(
        r#"{"timestamp":1800000000000,"type":"message","role":"user","cwd":"C:/work/two","content":[{"type":"input_text","text":"<user_query>查日志</user_query>"}]}"#,
        "\n",
    );
    let qwen = concat!(r#"{"timestamp":1800000000000,"type":"user","cwd":"C:/work/three","message":{"role":"user","parts":[{"text":"写测试"}]}}"#, "\n",);
    let (relay, fs) = fakes(&[
        ("C:/home/.qoder/projects/p/a.jsonl", claude),
        ("C:/home/.codebuddy/projects/p/b.jsonl", buddy),
        ("C:/home/.qwen/projects/p/chats/c.jsonl", qwen),
        ("C:/home/.qoder/projects/p/agent-sub.jsonl", claude),
    ]);
    let world = World::on(relay, fs, Fake::new().at(1_800_000_001_000));
    let mut found: Vec<(String, String)> = world.sessions().into_iter().map(|one| (one.agent, one.title)).collect();
    found.sort();
    let wanted = [("codebuddy", "查日志"), ("qoder", "改样式"), ("qwen", "写测试")];
    assert_eq!(found, wanted.map(|(agent, title)| (agent.to_owned(), title.to_owned())));
}
