mod support;

use serde_json::json;
use support::{
    CREDENTIALS, NOW, Stage, World, credentials, listening, printed, program, usage_body,
};

const SECRETS: [&str; 5] = [
    "sk-ant-FAKE-claude",
    "FAKE-magpie-key",
    "FAKE-codex-token",
    "ya29.FAKE-gemini",
    "FAKE-csrf-token",
];

fn stage() -> Stage {
    let settings = json!({ "env": { "ANTHROPIC_BASE_URL": "http://127.0.0.1:8317", "ANTHROPIC_AUTH_TOKEN": SECRETS[1] } });
    let stage = Stage::new()
        .set("askAnthropic", true)
        .set("codexOfficial", true)
        .set("bar", "always")
        .set("alertPercent", 70)
        .file("C:/home/.claude/settings.json", settings.to_string())
        .file(CREDENTIALS, credentials(SECRETS[0], NOW + 3_600_000))
        .file(
            "C:/home/.codex/auth.json",
            json!({ "tokens": { "access_token": SECRETS[2], "account_id": "account-1" } })
                .to_string(),
        )
        .file(
            "C:/home/.gemini/oauth_creds.json",
            json!({ "access_token": SECRETS[3], "expiry_date": NOW + 3_600_000 }).to_string(),
        )
        .file(
            "C:/home/.gemini/antigravity/daemon/one.json",
            json!({ "pid": 77, "httpPort": 4100, "csrfToken": SECRETS[4] }).to_string(),
        );
    stage
        .process
        .add_process(program(77, "language_server_windows.exe", &[]));
    stage.process.set_output("agy", printed("{}"));
    stage.process.set_output("netstat", listening(4100, 77));
    stage
}

fn echo() -> String {
    SECRETS.join(" ")
}

fn searched(world: &mut World) -> String {
    let page = World::page();
    let tree = serde_json::to_string(&world.fake.render(&page)).expect("tree");
    let mut all = vec![tree, world.texts().join("\n")];
    all.push(serde_json::to_string(&world.fake.saved()).expect("state"));
    all.push(format!("{:?}", world.banner()));
    all.push(format!("{:?}", world.trail()));
    all.push(format!("{:?}", world.stage.process.runs()));
    all.push(format!("{:?}", world.fake.calls()));
    all.push(format!("{:?}", world.fake.plugin().report()));
    for folder in world.stage.process.runs().into_iter().filter_map(|run| run.cwd) {
        let written = world.stage.fs.file(&format!("{folder}/fuyu-claude-usage-settings.json")).unwrap_or_default();
        all.push(String::from_utf8_lossy(&written).into_owned());
    }
    all.join("\n")
}

fn leaked(world: &mut World) -> Vec<&'static str> {
    let all = searched(world);
    SECRETS
        .into_iter()
        .filter(|secret| all.contains(secret))
        .collect()
}

fn carried(world: &World) -> Vec<(String, &'static str)> {
    let mut found = Vec::new();
    for request in world.asked() {
        assert!(
            !SECRETS.iter().any(|secret| request.url.contains(secret)
                || format!("{:?}", request.body).contains(secret)),
            "{}",
            request.url
        );
        for (_, value) in &request.headers {
            found.extend(
                SECRETS
                    .into_iter()
                    .filter(|secret| value.contains(secret))
                    .map(|secret| (request.url.clone(), secret)),
            );
        }
    }
    found
}

#[test]
fn logins_go_only_to_their_own_service_and_nowhere_else() {
    let quota = json!({ "groups": [{ "buckets": [{ "bucketId": "gemini-5h", "remainingFraction": 0.1 }, { "bucketId": "gemini-weekly", "remainingFraction": 0.5 }] }] });
    let stage = stage()
        .answer("magpie/quotas", 200, &echo())
        .answer("api/oauth/usage", 200, &usage_body(91.0, 40.0))
        .answer("wham/usage", 200, &json!({ "plan_type": "pro", "rate_limit": { "primary_window": { "used_percent": 50, "limit_window_seconds": 18000 } } }).to_string())
        .answer("reset-credits", 200, &json!({ "available_count": 1 }).to_string())
        .answer("RetrieveUserQuotaSummary", 200, &quota.to_string())
        .answer("GetUserStatus", 200, &echo());
    let mut world = stage.start();

    assert!(world.shows("91%"), "{:?}", world.texts());
    let sent = carried(&world);
    let to = |secret: &str| -> Vec<&str> {
        sent.iter()
            .filter(|(_, found)| *found == secret)
            .map(|(url, _)| url.as_str())
            .collect()
    };
    assert_eq!(
        to(SECRETS[0]),
        ["https://api.anthropic.com/api/oauth/usage?cedar_ember=1"]
    );
    assert_eq!(to(SECRETS[1]), ["http://127.0.0.1:8317/v1/magpie/quotas"]);
    assert_eq!((to(SECRETS[2]).len(), to(SECRETS[4]).len()), (2, 2));
    assert!(
        to(SECRETS[2])
            .iter()
            .all(|url| url.starts_with("https://chatgpt.com/backend-api/wham/"))
    );
    assert!(
        to(SECRETS[4])
            .iter()
            .all(|url| url.starts_with("http://127.0.0.1:4100/"))
    );
    assert!(to(SECRETS[3]).is_empty());
    let sent = world.asked();
    assert!(
        !sent.iter().any(
            |request| format!("{:?}{:?}", request.headers, request.body).contains("never-read")
        )
    );
    assert_eq!(
        world.stage.fs.file(CREDENTIALS).as_deref(),
        Some(credentials(SECRETS[0], NOW + 3_600_000).as_bytes())
    );
    assert_eq!(leaked(&mut world), Vec::<&str>::new());
}

#[test]
fn an_answer_that_repeats_the_login_never_reaches_the_screen() {
    let stage = stage()
        .answer("magpie/quotas", 500, &echo())
        .answer("api/oauth/usage", 401, &echo())
        .answer("chatgpt.com", 403, &echo())
        .answer("127.0.0.1:4100", 500, &echo())
        .answer("googleapis.com", 401, &echo());
    let mut world = stage.start();
    world.later(3_600_000);
    assert!(!world.asked().is_empty());
    assert_eq!(leaked(&mut world), Vec::<&str>::new());
}

#[test]
fn the_saved_antigravity_login_only_goes_to_google() {
    let quota = json!({ "groups": [{ "buckets": [{ "bucketId": "gemini-5h", "remainingFraction": 0.2 }] }] });
    let stage = Stage::new()
        .set("claude", false)
        .set("codex", false)
        .file(
            "C:/home/.gemini/oauth_creds.json",
            json!({ "access_token": SECRETS[3] }).to_string(),
        )
        .answer("retrieveUserQuotaSummary", 200, &quota.to_string());
    let mut world = stage.start();
    assert!(world.shows("80%"), "{:?}", world.texts());
    let sent = carried(&world);
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0]
            .0
            .starts_with("https://daily-cloudcode-pa.googleapis.com/")
    );
    assert_eq!(leaked(&mut world), Vec::<&str>::new());
}

#[test]
fn process_env_secrets_never_leak_to_page_state_or_wrong_hosts() {
    let secret = "sk-env-FAKE-do-not-leak";
    let stage = Stage::new()
        .set("claude", false)
        .set("codex", false)
        .set("antigravity", false)
        .set("kimi", true)
        .set("glm", true)
        .answer("coding/v1/usages", 200, &json!({ "usages": { "limit_5h": { "used_ratio": 0.1 } } }).to_string());
    stage.process.set_output(
        "cmd",
        printed(&format!(
            "ANTHROPIC_BASE_URL=https://api.kimi.com/coding/\r\nANTHROPIC_AUTH_TOKEN={secret}\r\n"
        )),
    );
    let mut world = stage.start();
    assert!(world.shows("10%"), "{:?}", world.texts());
    let asked = world.asked();
    assert_eq!(asked.len(), 1);
    assert_eq!(asked[0].url, "https://api.kimi.com/coding/v1/usages");
    assert!(!searched(&mut world).contains(secret));
}

#[test]
fn dsh_and_cursor_credentials_never_leak_to_page_state_or_other_hosts() {
    use fuyu_system_data::db::{Page, Value as DbValue};

    let dsh_secret = "sk-dsh-FAKE-secret";
    let cursor_secret = "eyJ.cursor-FAKE-secret";
    let stage = Stage::new()
        .set("claude", false)
        .set("codex", false)
        .set("antigravity", false)
        .set("dsh", true)
        .set("cursor", true)
        .file(
            "C:/home/.dsh/.credentials.yaml",
            format!("version: 1\nrefs:\n  DEEPSEEK_API_KEY: {dsh_secret}\n"),
        )
        .file(
            "C:/home/AppData/Roaming/Cursor/User/globalStorage/state.vscdb",
            "sqlite",
        )
        .answer("api.deepseek.com/user/balance", 401, &format!("{dsh_secret} {cursor_secret}"))
        .answer("GetCurrentPeriodUsage", 401, &format!("{dsh_secret} {cursor_secret}"));
    stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![vec![DbValue::Text(cursor_secret.to_owned())]],
    });
    stage.db.answer(Page {
        columns: vec!["value".to_owned()],
        rows: vec![],
    });
    let mut world = stage.start();
    let dump = searched(&mut world);
    assert!(!dump.contains(dsh_secret) && !dump.contains(cursor_secret));
    for request in world.asked() {
        let headers = format!("{:?}", request.headers);
        if request.url.contains("deepseek.com") {
            assert!(!headers.contains(cursor_secret));
        }
        if request.url.contains("cursor.sh") {
            assert!(!headers.contains(dsh_secret));
        }
    }
}
