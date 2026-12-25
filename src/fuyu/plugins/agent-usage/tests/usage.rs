mod support;

use fuyu_contracts_ai::usage::{AgentUsageV1, Source};
use fuyu_plugin::fake::assert_texts;
use fuyu_plugin::{Plugin, view::Tone};
use fuyu_system_net::net::ProxyChoice;
use serde_json::{Value, json};
use support::{CREDENTIALS, NOW, Stage, World, credentials, listening, printed, program, rollout, usage_body};

const MINUTES: u64 = 60_000;

fn only_claude() -> Stage {
    Stage::new().set("codex", false).set("antigravity", false)
}

fn only_codex() -> Stage {
    Stage::new().set("claude", false).set("antigravity", false)
}

fn only_antigravity() -> Stage {
    Stage::new().set("claude", false).set("codex", false)
}

fn control(limits: Value) -> String {
    let answer = json!({ "type": "control_response", "response": { "subtype": "success", "request_id": "fuyu-usage", "response": { "rate_limits": limits } } });
    format!("{{\"type\":\"system\"}}\n{answer}\n")
}

#[test]
fn both_string_files_have_the_same_keys() {
    assert_texts(agent_usage::Limits::TEXT);
}

#[test]
fn a_fresh_snapshot_is_shown_without_asking_anyone() {
    let mut world = only_claude()
        .hud(42.0, 71.0, "2027-01-15T07:58:00Z")
        .start();
    for words in [
        "Claude Code",
        "Max 20x",
        "42% · 2 小时后重置",
        "71% · 3 天后重置",
        "2 分钟前更新 · 来自 claude-hud",
    ] {
        assert!(world.shows(words), "{words}: {:?}", world.texts());
    }
    assert!(world.asked().is_empty());
    assert!(
        world
            .stage
            .process
            .runs()
            .iter()
            .all(|run| run.program == "cmd" || run.program == "reg")
    );
}

#[test]
fn old_numbers_say_so_and_windows_that_reset_since_are_gone() {
    let mut world = only_claude()
        .set("askWhenStale", false)
        .hud(42.0, 71.0, "2027-01-15T06:00:00Z")
        .start();
    assert!(
        world.shows("可能已过时：2 小时前更新 · 来自 claude-hud"),
        "{:?}",
        world.texts()
    );
    assert!(world.shows("claude-hud 只在终端里"));
    world.later(3 * 60 * MINUTES);
    assert!(!world.shows("42%"), "{:?}", world.texts());
    assert!(world.shows("71%"));
    world.later(4 * 24 * 60 * MINUTES);
    assert!(world.shows("已过期"), "{:?}", world.texts());
}

#[test]
fn claude_code_is_asked_first_with_its_hooks_off() {
    let stage = only_claude().file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 3_600_000));
    stage.process.set_output("claude", printed(&control(json!({ "limits": [{ "kind": "session", "percent": 12.0 }, { "kind": "weekly_all", "percent": 34.0 }] }))));
    let mut world = stage.start();

    assert!(
        world.shows("12%") && world.shows("34%"),
        "{:?}",
        world.texts()
    );
    assert!(world.asked().is_empty());
    let run = world
        .stage
        .process
        .runs()
        .into_iter()
        .find(|run| run.program == "claude")
        .expect("asked claude");
    assert_eq!(
        run.args.last().map(String::as_str),
        Some("C:/temp/fuyu-claude-usage-settings.json")
    );
    assert_eq!(
        world
            .stage
            .fs
            .file("C:/temp/fuyu-claude-usage-settings.json")
            .as_deref(),
        Some(br#"{"disableAllHooks":true}"#.as_slice())
    );
    assert!(run.env_remove.iter().any(|name| name == "CLAUDECODE") && !run.env.contains_key("CLAUDECODE"));
    assert_eq!(
        run.env.get("HTTPS_PROXY").map(String::as_str),
        Some("http://127.0.0.1:7890")
    );
    assert!(
        run.stdin
            .as_deref()
            .is_some_and(|stdin| stdin.contains("get_usage"))
    );
}

#[test]
fn without_claude_code_the_saved_login_asks_at_most_every_quarter_hour() {
    let stage = only_claude().file(
        CREDENTIALS,
        credentials("sk-ant-FAKE", NOW + 30 * 24 * 3_600_000),
    );
    let stage = stage.answer("api/oauth/usage", 500, "");
    let mut world = stage.start();
    assert!(world.shows("Anthropic 返回了错误"), "{:?}", world.texts());
    assert_eq!(world.asked().len(), 1);
    world.later(14 * MINUTES);
    assert_eq!(world.asked().len(), 1);
    world.later(MINUTES);
    assert_eq!(world.asked().len(), 2);
    world.later(29 * MINUTES);
    assert_eq!(world.asked().len(), 2);
    world.later(MINUTES);
    assert_eq!(world.asked().len(), 3);
    world.click("刷新");
    assert_eq!(world.asked().len(), 3);
    world.later(MINUTES);
    world
        .stage
        .net
        .route("api/oauth/usage", 200, &usage_body(5.0, 6.0));
    world.click("刷新");
    assert_eq!(world.asked().len(), 4);
    assert!(
        world.shows("5%") && !world.shows("返回了错误"),
        "{:?}",
        world.texts()
    );
}

#[test]
fn without_a_proxy_nothing_is_sent_to_anthropic() {
    let stage = only_claude()
        .set("askAnthropic", true)
        .file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 3_600_000));
    stage
        .process
        .set_output("reg", printed("    ProxyEnable    REG_DWORD    0x0\r\n"));
    let mut world = stage
        .answer("api/oauth/usage", 200, &usage_body(5.0, 6.0))
        .start();
    assert!(world.shows("没有代理"), "{:?}", world.texts());
    assert!(world.asked().is_empty());
}

#[test]
fn anthropic_is_only_asked_through_the_proxy_of_the_page_or_the_system() {
    for (setting, used) in [
        ("", "http://127.0.0.1:7890"),
        ("10.0.0.1:8080", "http://10.0.0.1:8080"),
    ] {
        let stage = only_claude()
            .set("askAnthropic", true)
            .set("proxy", setting)
            .file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 3_600_000));
        let world = stage
            .answer("api/oauth/usage", 200, &usage_body(5.0, 6.0))
            .start();
        let asked = world.asked();
        assert_eq!(asked.len(), 1);
        assert_eq!(
            asked[0].proxy,
            ProxyChoice::Url {
                url: used.to_owned()
            }
        );
        assert!(asked[0].no_redirect);
    }
}

#[test]
fn signing_in_again_is_picked_up_at_once() {
    let stage = only_claude().file(CREDENTIALS, credentials("sk-ant-old", NOW - 1));
    let mut world = stage
        .answer("api/oauth/usage", 200, &usage_body(8.0, 9.0))
        .start();
    assert!(world.shows("登录已过期"), "{:?}", world.texts());
    assert!(world.asked().is_empty());
    world.stage.fs.put(
        CREDENTIALS,
        credentials("sk-ant-new-login", NOW + 3_600_000),
    );
    world.later(30_000);
    assert!(world.shows("8%"), "{:?}", world.texts());
}

#[test]
fn an_account_with_only_the_desktop_app_shows_its_record() {
    let history = json!({ "samples": [
        { "t": NOW - 5 * 60_000, "org": "other", "u": { "fh": 99 } },
        { "t": NOW - 10 * 60_000, "org": "mine", "u": { "fh": 33, "sd": 44 } },
    ] });
    let config = json!({ "oauthAccount": { "accountUuid": "a", "organizationUuid": "mine" } });
    let mut world = only_claude()
        .file("C:/home/.claude.json", config.to_string())
        .file("C:/home/AppData/Local/Packages/Claude_abc/LocalCache/Roaming/Claude/plan-usage-history.json", history.to_string())
        .start();
    for words in ["33%", "44%", "来自 Claude 桌面应用"] {
        assert!(world.shows(words), "{words}: {:?}", world.texts());
    }
    assert!(
        !world.shows("claude auth login") && !world.shows("99%"),
        "{:?}",
        world.texts()
    );
}

#[test]
fn a_local_magpie_gateway_wins_and_nobody_else_is_asked() {
    let settings = json!({ "env": { "ANTHROPIC_BASE_URL": "http://localhost:8317/", "ANTHROPIC_API_KEY": "FAKE-magpie" } });
    let quotas = json!({ "data": [{ "provider": "x/claude", "plan": "max", "last": true, "windows": [
        { "name": "5 hours", "used": 21 }, { "name": "7 days", "used": 22 }, { "name": "7 days · Fable", "used": 23 },
    ] }] });
    let mut world = only_claude()
        .file("C:/home/.claude/settings.json", settings.to_string())
        .answer("magpie/quotas", 200, &quotas.to_string())
        .start();
    for words in ["21%", "22%", "Fable", "23%", "Max", "来自 magpie"] {
        assert!(world.shows(words), "{words}: {:?}", world.texts());
    }
    assert_eq!(world.urls(), ["http://localhost:8317/v1/magpie/quotas"]);
}

#[test]
fn codex_session_records_fill_both_windows() {
    let mut world = only_codex()
        .file(
            "C:/home/.codex/sessions/2027/01/15/rollout-a.jsonl",
            rollout(61.0, 92.0),
        )
        .start();
    for words in [
        "Codex",
        "Plus",
        "61% · 59 分钟后重置",
        "92% · 2 天后重置",
        "来自 Codex",
    ] {
        assert!(world.shows(words), "{words}: {:?}", world.texts());
    }
    assert!(world.asked().is_empty());
}

#[test]
fn the_codex_account_adds_free_resets_and_their_page_opens() {
    let limits = json!({ "plan_type": "pro", "rate_limit": { "primary_window": { "used_percent": 7, "limit_window_seconds": 18000, "reset_after_seconds": 3600 } } });
    let credits = json!({ "credits": [{ "id": "c1", "status": "available", "expires_at": NOW / 1000 + 7200 }, { "id": "c2", "status": "used" }] });
    let mut world = only_codex()
        .set("codexOfficial", true)
        .file(
            "C:/home/.codex/auth.json",
            json!({ "tokens": { "access_token": "FAKE-codex" } }).to_string(),
        )
        .answer("wham/usage", 200, &limits.to_string())
        .answer("reset-credits", 200, &credits.to_string())
        .start();
    assert!(
        world.shows("7%") && world.shows("免费重置卡 1 张"),
        "{:?}",
        world.texts()
    );
    let banner = world.banner().expect("expiring reset");
    assert_eq!(banner.title, "Codex 免费重置卡 2 小时后到期");
    world.click("去使用");
    assert_eq!(
        world.stage.shell.opened(),
        ["https://chatgpt.com/codex/settings/usage"]
    );
    world.later(MINUTES);
    assert_eq!(world.asked().len(), 2);
    world.later(5 * MINUTES);
    assert_eq!(world.asked().len(), 4);
}

#[test]
fn antigravity_is_grouped_like_agy_and_agy_fills_the_missing_week() {
    let cloud = json!({ "groups": [{ "buckets": [
        { "bucketId": "gemini-5h", "remainingFraction": 0.75 },
        { "bucketId": "3p-5h", "resetTime": "2027-01-15T12:00:00Z" },
        { "bucketId": "off", "window": "5h", "remainingFraction": 0.01, "disabled": true },
    ] }] });
    let week = json!({ "command": { "data": { "groups": [{ "buckets": [{ "id": "gemini-weekly", "window": "weekly", "remaining_fraction": 0.4 }] }] } } });
    let stage = only_antigravity()
        .file(
            "C:/home/.gemini/antigravity-cli/antigravity-oauth-token",
            json!({ "token": { "access_token": "ya29.FAKE" } }).to_string(),
        )
        .answer("retrieveUserQuotaSummary", 200, &cloud.to_string());
    stage.process.set_output("agy", printed(&week.to_string()));
    let mut world = stage.start();

    let texts = world.texts();
    let at = |words: &str| {
        texts
            .iter()
            .position(|text| text.contains(words))
            .unwrap_or_else(|| panic!("{words}: {texts:?}"))
    };
    assert!(!texts.iter().any(|text| text.contains("99%")), "{texts:?}");
    assert!(
        at("Gemini") < at("60%")
            && at("60%") < at("25%")
            && at("25%") < at("Claude / GPT")
            && at("Claude / GPT") < at("100%"),
        "{texts:?}"
    );
    let run = world
        .stage
        .process
        .runs()
        .into_iter()
        .find(|run| run.program == "agy")
        .expect("agy");
    assert_eq!(run.args, ["usage", "--output-format", "json"]);
}

#[test]
fn an_expired_antigravity_login_is_renewed_by_asking_agy_rarely() {
    let token =
        json!({ "token": { "access_token": "ya29.FAKE", "expiry": "2027-01-15T07:00:00Z" } });
    let stage = only_antigravity().file(
        "C:/home/.gemini/antigravity-cli/antigravity-oauth-token",
        token.to_string(),
    );
    stage
        .process
        .set_output("agy", printed("Error: authentication required."));
    let mut world = stage.start();
    assert!(world.shows("Antigravity 登录已过期"), "{:?}", world.texts());
    let asked = |world: &World| {
        world
            .stage
            .process
            .runs()
            .iter()
            .filter(|run| run.program == "agy")
            .count()
    };
    assert_eq!(asked(&world), 1);
    world.later(2 * MINUTES);
    assert_eq!(asked(&world), 1);
    world.later(14 * MINUTES);
    assert_eq!(asked(&world), 2);
    world.later(16 * MINUTES);
    assert_eq!(asked(&world), 2);
}

#[test]
fn an_alert_comes_once_when_a_limit_fills_and_again_when_it_resets() {
    let mut world = only_claude()
        .hud(50.0, 10.0, "2027-01-15T07:59:00Z")
        .start();
    assert!(world.banner().is_none());
    let snapshot = |used: u32| {
        json!({ "updated_at": "2027-01-15T07:59:00Z", "five_hour": { "used_percentage": used } })
            .to_string()
    };
    world.stage.fs.put(support::SNAPSHOT, snapshot(85));
    world.later(30_000);
    assert_eq!(
        world.banner().expect("alert").title,
        "Claude 5 小时额度已用 85%"
    );
    world.dismiss();
    assert!(world.banner().is_none());
    world.later(30_000);
    assert!(world.banner().is_none());
    world.stage.fs.put(support::SNAPSHOT, snapshot(55));
    world.later(30_000);
    assert!(world.banner().is_none(), "only 30 below the threshold counts");
    world.stage.fs.put(support::SNAPSHOT, snapshot(50));
    world.later(30_000);
    assert_eq!(
        world.banner().expect("alert").title,
        "Claude 5 小时额度已刷新"
    );
}

#[test]
fn a_limit_already_full_at_first_sight_does_not_alert() {
    let mut world = only_claude()
        .hud(95.0, 96.0, "2027-01-15T07:59:00Z")
        .start();
    world.later(30_000);
    assert!(world.banner().is_none());
}

#[test]
fn the_collapsed_bar_follows_its_setting() {
    let off = only_claude()
        .hud(95.0, 10.0, "2027-01-15T07:59:00Z")
        .start();
    assert!(off.trail().is_none());
    let high = only_claude()
        .set("bar", "high")
        .hud(60.0, 10.0, "2027-01-15T07:59:00Z")
        .start();
    assert!(high.trail().is_none());
    let always = only_claude()
        .set("bar", "always")
        .set("show", "remaining")
        .hud(95.0, 10.0, "2027-01-15T07:59:00Z")
        .start();
    let trail = always.trail().expect("bar");
    assert_eq!(
        (trail.text.as_str(), trail.tone, trail.name.as_str()),
        ("剩 5%", Tone::Danger, "Claude 5 小时额度剩 5%")
    );
}

#[test]
fn an_agent_switched_off_is_not_looked_at_and_others_can_read_the_rest() {
    let mut world = only_codex()
        .file(
            "C:/home/.codex/sessions/2027/01/15/rollout-a.jsonl",
            rollout(3.0, 4.0),
        )
        .file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 3_600_000))
        .start();
    assert!(!world.shows("Claude Code"));
    assert!(world.asked().is_empty());
    let report = world.fake.plugin().report();
    assert_eq!(report.accounts.len(), 1);
    assert_eq!(
        (
            report.accounts[0].id.as_str(),
            report.accounts[0].usage.source
        ),
        ("codex", Source::Codex)
    );
    assert_eq!(world.fake.serves(), [fuyu_contracts_ai::usage::SERVICE]);
    let _ = AgentUsageV1::report();
}

#[test]
fn a_computer_with_none_of_them_says_so() {
    let mut world = Stage::new().start();
    let texts = world.texts();
    assert!(
        texts.iter().any(|text| text == "还没有用量")
            || texts.iter().any(|text| text.contains("命令行还没登录")),
        "{texts:?}"
    );
}

#[test]
fn switching_the_claude_account_drops_the_numbers_of_the_old_one() {
    let account = |id: &str| json!({ "oauthAccount": { "accountUuid": id } }).to_string();
    let stage = only_claude()
        .set("askAnthropic", true)
        .file("C:/home/.claude.json", account("first"))
        .file(
            CREDENTIALS,
            credentials("sk-ant-FAKE", NOW + 30 * 24 * 3_600_000),
        );
    let mut world = stage
        .answer("api/oauth/usage", 200, &usage_body(55.0, 56.0))
        .start();
    assert!(world.shows("55%"), "{:?}", world.texts());
    world
        .stage
        .fs
        .put("C:/home/.claude.json", account("second-account"));
    world.stage.net.route("api/oauth/usage", 401, "");
    world.later(30_000);
    assert!(
        !world.shows("55%") && world.shows("重新登录"),
        "{:?}",
        world.texts()
    );
}

#[test]
fn signing_out_of_codex_drops_the_account_numbers_at_once() {
    let limits = json!({ "rate_limit": { "primary_window": { "used_percent": 77, "limit_window_seconds": 18000 } } });
    let mut world = only_codex()
        .set("codexOfficial", true)
        .file(
            "C:/home/.codex/auth.json",
            json!({ "tokens": { "access_token": "FAKE-codex" } }).to_string(),
        )
        .answer("wham/usage", 200, &limits.to_string())
        .start();
    assert!(world.shows("77%"), "{:?}", world.texts());
    world.stage.fs.put("C:/home/.codex/auth.json", "{}");
    world.later(30_000);
    assert!(!world.shows("77%"), "{:?}", world.texts());
}

#[test]
fn claude_codes_own_cached_numbers_count_only_for_the_signed_in_account() {
    let config = |owner: &str| {
        json!({
            "oauthAccount": { "accountUuid": "me" },
            "cachedUsageUtilization": { "accountUuid": owner, "fetchedAtMs": NOW - 60_000, "utilization": { "five_hour": { "utilization": 66 } } },
        })
        .to_string()
    };
    let mut mine = only_claude()
        .file("C:/home/.claude.json", config("me"))
        .start();
    assert!(mine.shows("66%"), "{:?}", mine.texts());
    let mut theirs = only_claude()
        .file("C:/home/.claude.json", config("someone-else"))
        .start();
    assert!(!theirs.shows("66%"), "{:?}", theirs.texts());
}

#[test]
fn the_newest_claude_code_inside_the_desktop_app_is_used_when_none_is_installed() {
    let root = "C:/home/AppData/Local/Claude-Data/claude_x/claude-code";
    let stage = only_claude()
        .file(&format!("{root}/2.1.9/claude.exe"), "")
        .file(&format!("{root}/2.1.10/bin/claude.exe"), "");
    let newest = format!("{root}/2.1.10/bin/claude.exe");
    stage.process.set_output(
        &newest,
        printed(&control(json!({ "five_hour": { "utilization": 13 } }))),
    );
    let mut world = stage.start();
    assert!(world.shows("13%"), "{:?}", world.texts());
    assert!(
        world
            .stage
            .process
            .runs()
            .iter()
            .any(|run| run.program == newest)
    );
}

#[test]
fn a_signed_out_claude_code_is_told_apart_from_one_that_cannot_connect() {
    let answer = |body: Value| {
        let line = json!({ "type": "control_response", "response": { "subtype": "success", "request_id": "fuyu-usage", "response": body } });
        agent_usage::claude::cli::answer(&line.to_string()).map(|result| result.err())
    };
    use fuyu_contracts_ai::usage::Problem;
    assert_eq!(
        answer(json!({ "rate_limits_available": false, "rate_limits": null })),
        Some(Some(Problem::NoCredentials))
    );
    assert_eq!(
        answer(json!({ "rate_limits": null })),
        Some(Some(Problem::Network))
    );
    assert_eq!(
        agent_usage::claude::cli::answer("{\"type\":\"system\"}").map(|result| result.err()),
        None
    );
}

#[test]
fn with_everything_switched_off_the_page_says_where_to_turn_it_on() {
    let mut world = only_claude().set("claude", false).start();
    assert!(world.shows("各家都关着"), "{:?}", world.texts());
}

#[test]
fn a_query_still_running_is_not_sent_again() {
    let stage = only_claude().set("askAnthropic", true).file(
        CREDENTIALS,
        credentials("sk-ant-FAKE", NOW + 30 * 24 * 3_600_000),
    );
    let mut world = stage.leave_net_unanswered().start();
    assert_eq!(world.fake.calls().len(), 1);
    world.later(2 * MINUTES);
}

#[test]
fn asking_anthropic_directly_keeps_the_chosen_interval() {
    let stage = only_claude()
        .set("askAnthropic", true)
        .set("intervalMinutes", 10)
        .file(
            CREDENTIALS,
            credentials("sk-ant-FAKE", NOW + 30 * 24 * 3_600_000),
        );
    let mut world = stage
        .answer("api/oauth/usage", 200, &usage_body(5.0, 6.0))
        .start();
    world.later(9 * MINUTES);
    assert_eq!(world.asked().len(), 1);
    world.later(MINUTES);
    assert_eq!(world.asked().len(), 2);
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
fn it_looks_every_half_minute_while_seen_and_every_five_minutes_otherwise() {
    let next = |world: &World| world.stage.timer.set_for("tick");
    let mut world = only_claude()
        .hud(42.0, 10.0, "2027-01-15T07:59:00Z")
        .start();
    assert_eq!(next(&world), Some(301_000));
    world.fake.show(&World::page());
    assert_eq!(next(&world), Some(30_000));
    world.later(30_000);
    assert_eq!(next(&world), Some(30_000));
    world.fake.hide(&World::page());
    world.later(30_000);
    assert_eq!(next(&world), Some(301_000));
    world.later(301_000);
    assert_eq!(next(&world), Some(301_000));
    let world = only_claude()
        .set("bar", "always")
        .hud(42.0, 10.0, "2027-01-15T07:59:00Z")
        .start();
    assert!(world.trail().is_some());
    assert_eq!(next(&world), Some(30_000));
}

#[test]
fn looking_every_five_minutes_still_asks_as_often_as_was_chosen() {
    let mut world = only_claude()
        .set("askAnthropic", true)
        .file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 30 * 24 * 3_600_000))
        .answer("api/oauth/usage", 200, &usage_body(5.0, 6.0))
        .start();
    for asked in 2..8 {
        let millis = world.stage.timer.set_for("tick").expect("set");
        world.later(millis);
        assert_eq!(world.asked().len(), asked);
    }
}

#[test]
fn refreshing_again_within_a_minute_says_how_long_to_wait() {
    let stage = only_claude().file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 3_600_000));
    stage.process.set_output("claude", printed(&control(json!({ "limits": [{ "kind": "session", "percent": 12.0 }] }))));
    let mut world = stage.start();
    world.fake.pass(20_000);
    world.click("刷新");
    assert!(world.shows("40 秒后能再查"), "{:?}", world.texts());
    world.fake.audit(&World::page());
    world.fake.pass(40_000);
    world.click("刷新");
    assert!(!world.shows("能再查"), "{:?}", world.texts());
}

#[test]
fn a_signed_out_claude_offers_the_sign_in_command_to_copy() {
    let mut world = only_claude()
        .file(CREDENTIALS, credentials("sk-ant-FAKE", NOW + 3_600_000))
        .answer("api/oauth/usage", 401, "")
        .start();
    assert!(world.shows("复制登录命令"), "{:?}", world.texts());
    world.fake.audit(&World::page());
    world.click("复制登录命令");
    assert!(world.shows("已复制 claude auth login"), "{:?}", world.texts());
}

#[test]
fn magpie_reads_anthropic_variables_from_process_env() {
    let quotas = json!({ "data": [{ "provider": "x/claude", "plan": "pro", "last": true, "windows": [
        { "name": "5 hours", "used": 18 }, { "name": "7 days", "used": 29 },
    ] }] });
    let stage = only_claude().answer("magpie/quotas", 200, &quotas.to_string());
    stage.process.set_output(
        "cmd",
        printed("ANTHROPIC_BASE_URL=http://127.0.0.1:8317\r\nANTHROPIC_AUTH_TOKEN=FAKE-env-magpie\r\n"),
    );
    let mut world = stage.start();
    assert!(world.shows("18%") && world.shows("来自 magpie"), "{:?}", world.texts());
    assert_eq!(world.urls(), ["http://127.0.0.1:8317/v1/magpie/quotas"]);

    let mac_stage = only_claude()
        .system("macos")
        .answer("magpie/quotas", 200, &quotas.to_string());
    mac_stage.process.set_login_env(
        [
            ("ANTHROPIC_BASE_URL".to_owned(), "http://localhost:8318".to_owned()),
            ("ANTHROPIC_API_KEY".to_owned(), "FAKE-mac-magpie".to_owned()),
        ]
        .into_iter()
        .collect(),
    );
    let mut mac_world = mac_stage.start();
    assert!(mac_world.shows("29%") && mac_world.shows("来自 magpie"), "{:?}", mac_world.texts());
    assert_eq!(mac_world.urls(), ["http://localhost:8318/v1/magpie/quotas"]);
}
