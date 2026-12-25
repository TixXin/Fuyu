mod support;

use serde_json::json;
use support::World;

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
        r#"{"type":"user","cwd":"C:/work/one","message":{"role":"user","content":"改样式"}}"#,
        "\n",
        r#"{"type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"改好了"}]}}"#,
    );
    let buddy = concat!(
        r#"{"type":"message","role":"user","cwd":"C:/work/two","content":[{"type":"input_text","text":"<user_query>查日志</user_query>"}]}"#,
        "\n",
    );
    let qwen = concat!(r#"{"type":"user","cwd":"C:/work/three","message":{"role":"user","parts":[{"text":"写测试"}]}}"#, "\n",);
    let mut world = World::new(&[
        ("C:/home/.qoder/projects/p/a.jsonl", claude),
        ("C:/home/.codebuddy/projects/p/b.jsonl", buddy),
        ("C:/home/.qwen/projects/p/chats/c.jsonl", qwen),
        ("C:/home/.qoder/projects/p/agent-sub.jsonl", claude),
    ]);
    for words in ["改样式", "查日志", "写测试", "Qoder", "CodeBuddy", "Qwen Code"] {
        assert!(world.has(words), "{words}: {:?}", world.rows());
    }
    assert_eq!(world.rows().iter().filter(|text| *text == "改样式").count(), 1);
    assert!(world.fake.banner("notice").is_none());
}
