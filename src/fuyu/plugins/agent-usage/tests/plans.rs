mod support;

use agent_usage::plan::{Plan, glm, kimi, route};
use fuyu_contracts_ai::usage::Problem;
use fuyu_system_net::net::ProxyChoice;
use serde_json::json;
use support::{Stage, World};

const MINUTE: u64 = 60_000;
const BIGMODEL: &str = "https://open.bigmodel.cn/api/monitor/usage/quota/limit";

fn only(plan: &'static str) -> Stage {
    Stage::new()
        .set("claude", false)
        .set("codex", false)
        .set("antigravity", false)
        .set(plan, true)
}

fn tree(world: &mut World) -> String {
    serde_json::to_string(&world.fake.render(&World::page())).expect("tree")
}

fn glm_answer(five: f64) -> String {
    json!({ "code": 200, "success": true, "data": { "level": "pro", "limits": [
        { "type": "TOKENS_LIMIT", "unit": 3, "percentage": five },
        { "type": "TOKENS_LIMIT", "unit": 6, "percentage": 0.5 },
        { "type": "TIME_LIMIT", "unit": 5, "percentage": 7 },
    ] } })
    .to_string()
}

fn settings(base: &str, token: &str) -> String {
    json!({ "env": { "ANTHROPIC_BASE_URL": base, "ANTHROPIC_AUTH_TOKEN": token } }).to_string()
}

#[test]
fn a_saved_key_is_filled_in_by_the_main_program_for_its_own_host_only() {
    let stage = only("glm").answer("quota/limit", 200, &glm_answer(12.0));
    stage.secrets.put("test-plugin", "glm", "FAKE-saved-key");
    let mut world = stage.start();
    for words in ["GLM Coding Pro", "12%", "50%", "本月 MCP", "7%", "来自智谱"] {
        assert!(world.shows(words), "{words}: {:?}", world.texts());
    }
    assert!(tree(&mut world).contains("已保存"));
    let sent = world.asked();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].url, BIGMODEL);
    assert_eq!(sent[0].proxy, ProxyChoice::Direct);
    assert!(sent[0].no_redirect);
    assert!(
        sent[0]
            .headers
            .iter()
            .all(|(name, _)| name != "Authorization")
    );
    let secret = &sent[0].secret_headers[0];
    assert_eq!(
        (
            secret.name.as_str(),
            secret.secret.as_str(),
            secret.host.as_str(),
            secret.prefix.as_str()
        ),
        ("Authorization", "glm", "open.bigmodel.cn", "")
    );
}

#[test]
fn a_key_typed_on_the_page_is_asked_with_at_once_and_stays_out_of_sight() {
    let mut world = only("kimi")
        .answer(
            "coding/v1/usages",
            200,
            &json!({ "usages": { "limit_5h": { "used_ratio": 0.301 } } }).to_string(),
        )
        .start();
    assert!(world.shows("还没有 API Key"), "{:?}", world.texts());
    assert!(world.asked().is_empty());

    world.fake.fill(&World::page(), "kimi", "sk-FAKE-typed");
    assert!(world.shows("31%"), "{:?}", world.texts());
    assert_eq!(world.asked()[0].secret_headers[0].prefix, "Bearer ");
    let page = tree(&mut world);
    let state = serde_json::to_string(&world.fake.saved()).expect("state");
    assert!(!page.contains("sk-FAKE-typed") && !state.contains("sk-FAKE-typed"));
    assert!(!format!("{:?}", world.asked()).contains("sk-FAKE-typed"));

    world.click_row("kimi.forget");
    assert!(
        !world.shows("31%") && world.shows("还没有 API Key"),
        "{:?}",
        world.texts()
    );
}

#[test]
fn a_key_that_does_not_look_like_one_is_not_kept() {
    let mut world = only("glm").start();
    world.fake.fill(&World::page(), "glm", "two words");
    assert!(tree(&mut world).contains("这不像一个 API Key"));
    assert!(world.asked().is_empty());
}

#[test]
fn the_key_in_claude_settings_follows_its_own_address() {
    let stage = only("glm")
        .file(
            "C:/home/.claude/settings.json",
            settings("https://api.z.ai/api/anthropic", "FAKE-zai"),
        )
        .answer("quota/limit", 200, &glm_answer(44.0));
    let mut world = stage.start();
    assert!(world.shows("44%"), "{:?}", world.texts());
    let sent = world.asked();
    assert_eq!(
        sent[0].url,
        "https://api.z.ai/api/monitor/usage/quota/limit"
    );
    assert!(
        sent[0]
            .headers
            .contains(&("Authorization".to_owned(), "FAKE-zai".to_owned()))
    );
    let state = serde_json::to_string(&world.fake.saved()).expect("state");
    assert!(!state.contains("FAKE-zai"), "{state}");

    world.stage.fs.put(
        "C:/home/.claude/settings.json",
        settings("https://api.anthropic.com", "FAKE-other"),
    );
    world.later(30_000);
    assert!(
        !world.shows("44%") && world.shows("还没有 API Key"),
        "{:?}",
        world.texts()
    );
    assert_eq!(world.asked().len(), 1);
}

#[test]
fn lookalike_and_plain_http_addresses_get_no_key() {
    for base in [
        "https://bigmodel.cn.evil.com/",
        "http://open.bigmodel.cn/",
        "https://x@open.bigmodel.cn/",
        "https://notkimi.com/",
    ] {
        assert_eq!(route(base, Plan::Glm), None, "{base}");
        assert_eq!(route(base, Plan::Kimi), None, "{base}");
    }
    assert_eq!(
        route("https://open.bigmodel.cn/api/anthropic", Plan::Glm),
        Some(Plan::Glm)
    );
    assert_eq!(
        route("https://api.moonshot.cn/anthropic", Plan::Kimi),
        Some(Plan::Kimi)
    );
}

#[test]
fn a_rejected_key_drops_the_numbers_and_a_busy_service_keeps_them() {
    let stage = only("glm").answer("quota/limit", 200, &glm_answer(12.0));
    stage.secrets.put("test-plugin", "glm", "FAKE-saved-key");
    let mut world = stage.start();
    world.stage.net.route("quota/limit", 429, "");
    world.later(MINUTE);
    assert!(
        world.shows("12%") && world.shows("请求过于频繁"),
        "{:?}",
        world.texts()
    );
    world.stage.net.route("quota/limit", 401, "");
    world.later(MINUTE);
    assert!(
        !world.shows("12%") && world.shows("不被接受"),
        "{:?}",
        world.texts()
    );
}

#[test]
fn both_shapes_of_answer_are_read() {
    assert_eq!(
        glm("{\"success\":false}", 0).err(),
        Some(Problem::Forbidden)
    );
    let older = json!({
        "usage": { "limit": "100", "remaining": "25" },
        "limits": [{ "window": { "duration": 300, "timeUnit": "TIME_UNIT_MINUTE" }, "detail": { "limit": 50, "used": 5, "resetTime": "2027-01-15T10:00:00Z" } }],
    });
    let usage = kimi(&older.to_string()).expect("usage");
    let used = |window: &Option<fuyu_contracts_ai::usage::Window>| {
        window.as_ref().map(|window| window.used)
    };
    assert_eq!(
        (used(&usage.five_hour), used(&usage.seven_day)),
        (Some(10.0), Some(75.0))
    );
    assert_eq!(kimi("{}").err(), Some(Problem::InvalidResponse));
}

#[test]
fn glm_and_kimi_read_keys_from_process_env_when_settings_has_none() {
    let stage = only("glm")
        .file(
            "C:/home/.claude/settings.json",
            settings("https://api.anthropic.com", "FAKE-ant"),
        )
        .answer("quota/limit", 200, &glm_answer(33.0));
    stage.process.set_output(
        "cmd",
        support::printed(
            "ANTHROPIC_BASE_URL=https://open.bigmodel.cn/api/anthropic\r\nANTHROPIC_AUTH_TOKEN=FAKE-env-glm\r\n",
        ),
    );
    let mut world = stage.start();
    assert!(world.shows("33%"), "{:?}", world.texts());
    assert_eq!(world.asked()[0].url, BIGMODEL);
    let state = serde_json::to_string(&world.fake.saved()).expect("state");
    assert!(!state.contains("FAKE-env-glm"));

    let kimi_stage = only("kimi")
        .system("macos")
        .answer(
            "coding/v1/usages",
            200,
            &json!({ "usages": { "limit_5h": { "used_ratio": 0.4 } } }).to_string(),
        );
    kimi_stage.process.set_login_env(
        [
            ("ANTHROPIC_BASE_URL".to_owned(), "https://api.kimi.com/coding/".to_owned()),
            ("ANTHROPIC_API_KEY".to_owned(), "FAKE-env-kimi".to_owned()),
        ]
        .into_iter()
        .collect(),
    );
    let mut kimi_world = kimi_stage.start();
    assert!(kimi_world.shows("40%"), "{:?}", kimi_world.texts());
    let kimi_state = serde_json::to_string(&kimi_world.fake.saved()).expect("state");
    assert!(!kimi_state.contains("FAKE-env-kimi"));
}

fn old_glm(chosen: bool) -> World {
    let stage = Stage::new()
        .set("claude", false)
        .set("codex", false)
        .set("antigravity", false)
        .set("glm", true);
    stage
        .secrets
        .put("test-plugin", "glm", r#"{"key":"id.FAKE","platform":"zai"}"#);
    if chosen {
        stage.legacy.choose("glmPlatform");
    }
    stage.start()
}

#[test]
fn an_old_glm_key_of_the_international_platform_brings_its_platform_with_it() {
    let world = old_glm(false);
    assert_eq!(world.stage.legacy.carried()["glmPlatform"], "zai");
    let urls = world.urls();
    assert!(
        urls.iter().all(|url| !url.contains("open.bigmodel.cn")),
        "{urls:?}"
    );
    assert!(!format!("{:?}", world.asked()).contains("platform"));
}

#[test]
fn an_international_key_is_not_sent_to_the_platform_the_user_chose_instead() {
    let mut world = old_glm(true);
    assert!(world.asked().is_empty(), "{:?}", world.urls());
    assert!(world.shows("还没有 API Key"), "{:?}", world.texts());
}

#[test]
fn without_a_key_the_next_look_waits_five_minutes() {
    let mut world = only("kimi")
        .answer(
            "coding/v1/usages",
            200,
            &json!({ "usages": { "limit_5h": { "used_ratio": 0.301 } } }).to_string(),
        )
        .start();
    assert!(world.shows("还没有 API Key"), "{:?}", world.texts());
    world.stage.secrets.put("test-plugin", "kimi", "sk-FAKE-elsewhere");
    world.later(30_000);
    assert!(world.asked().is_empty());
    world.later(5 * 60_000);
    assert!(world.shows("31%"), "{:?}", world.texts());
}
