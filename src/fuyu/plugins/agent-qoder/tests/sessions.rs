mod support;

use fuyu_plugin::fake::Fake;
use serde_json::json;
use support::{World, fakes};

#[test]
fn hooks_make_rows_named_after_their_agent() {
    let mut world = World::new(&[]);
    world.says("codebuddy", "UserPromptSubmit", json!({ "prompt": "修一下登录" }));
    assert!(world.has("修一下登录") && world.has("CodeBuddy"), "{:?}", world.rows());
    world.says("codebuddy", "Stop", json!({}));
    assert_eq!(world.fake.banner("notice").expect("notice").title, "CodeBuddy 做完了");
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
    let mut world = World::on(relay, fs, Fake::new().at(1_800_000_001_000));
    for words in ["改样式", "查日志", "写测试", "Qoder", "CodeBuddy", "Qwen Code"] {
        assert!(world.has(words), "{words}: {:?}", world.rows());
    }
    assert_eq!(world.rows().iter().filter(|text| *text == "改样式").count(), 1);
    assert!(world.fake.banner("notice").is_none());
}
