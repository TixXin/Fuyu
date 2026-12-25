mod support;

use serde_json::json;
use support::{Stage, listening, printed, program, rollout};

fn only_codex() -> Stage {
    Stage::new().set("claude", false).set("antigravity", false)
}

fn only_antigravity() -> Stage {
    Stage::new().set("claude", false).set("codex", false)
}

#[test]
fn a_running_language_server_answers_with_the_plan() {
    let summary = json!({ "response": { "groups": [{ "buckets": [{ "bucketId": "gemini-5h", "remainingFraction": "0.9" }, { "bucketId": "gemini-weekly", "remainingFraction": 0.8 }] }] } });
    let status = json!({ "userStatus": { "userTier": { "name": "Ultra" } } });
    let daemon = json!({ "pid": 9, "httpPort": 4200, "csrfToken": "FAKE" });
    let stage = only_antigravity()
        .file("C:/home/.gemini/antigravity/daemon/live.json", daemon.to_string())
        .answer("RetrieveUserQuotaSummary", 200, &summary.to_string())
        .answer("GetUserStatus", 200, &status.to_string());
    stage
        .process
        .add_process(program(9, "language_server.exe", &[]));
    stage.process.set_output("netstat", listening(4200, 9));
    let mut world = stage.start();
    for words in ["10%", "20%", "Ultra", "来自 Antigravity 本地服务"] {
        assert!(world.shows(words), "{words}: {:?}", world.texts());
    }
    assert!(
        world
            .urls()
            .iter()
            .all(|url| url.starts_with("http://127.0.0.1:4200/")),
        "{:?}",
        world.urls()
    );
    assert!(world.asked().iter().all(|request| request.no_redirect));
}

#[test]
fn a_daemon_port_that_another_process_holds_gets_no_token() {
    let daemon = json!({ "pid": 9, "httpPort": 4200, "csrfToken": "FAKE" }).to_string();
    let taken = "  TCP    127.0.0.1:4200     0.0.0.0:0      LISTENING       5\r\n";
    let shared = format!("  TCP    0.0.0.0:4200     0.0.0.0:0      LISTENING       9\r\n{taken}");
    for printing in [taken.to_owned(), shared, String::new()] {
        let stage = only_antigravity()
            .file("C:/home/.gemini/antigravity/daemon/live.json", daemon.clone());
        stage
            .process
            .add_process(program(9, "language_server.exe", &[]));
        stage.process.set_output("netstat", printed(&printing));
        let world = stage.start();
        assert!(world.urls().is_empty(), "{printing}: {:?}", world.urls());
    }
}

#[test]
fn a_codex_address_that_is_not_https_gets_no_request_at_all() {
    for config in [
        "chatgpt_base_url = \"http://relay.example.com/backend-api\"",
        "profile = \"work\"\n[profiles.work]\nchatgpt_base_url = \"http://relay.example.com\"",
    ] {
        let mut world = only_codex()
            .set("codexOfficial", true)
            .file(
                "C:/home/.codex/auth.json",
                json!({ "tokens": { "access_token": "FAKE" } }).to_string(),
            )
            .file("C:/home/.codex/config.toml", config)
            .file(
                "C:/home/.codex/sessions/2027/01/15/rollout-a.jsonl",
                rollout(61.0, 92.0),
            )
            .start();
        assert!(
            world.shows("地址不是 https，没有查"),
            "{:?}",
            world.texts()
        );
        assert!(world.shows("61%"), "{:?}", world.texts());
        assert!(world.asked().is_empty(), "{:?}", world.urls());
    }
}

#[test]
fn a_codex_address_nothing_could_read_gets_no_request_at_all() {
    let world = only_codex()
        .set("codexOfficial", true)
        .file(
            "C:/home/.codex/auth.json",
            json!({ "tokens": { "access_token": "FAKE" } }).to_string(),
        )
        .file("C:/home/.codex/config.toml", "chatgpt_base_url = \"https://own.example\"")
        .without_parser()
        .start();
    assert!(world.asked().is_empty(), "{:?}", world.urls());
}

#[test]
fn a_codex_config_that_cannot_be_read_is_said_and_only_the_official_address_is_asked() {
    let mut world = only_codex()
        .set("codexOfficial", true)
        .file(
            "C:/home/.codex/auth.json",
            json!({ "tokens": { "access_token": "FAKE" } }).to_string(),
        )
        .file(
            "C:/home/.codex/config.toml",
            "chatgpt_base_url = \"https://own.example",
        )
        .start();
    assert!(world.shows("读不懂 Codex 的 config.toml"), "{:?}", world.texts());
    let urls = world.urls();
    assert!(!urls.is_empty());
    assert!(
        urls.iter()
            .all(|url| url.starts_with("https://chatgpt.com/")),
        "{urls:?}"
    );
}
