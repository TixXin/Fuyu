use super::source::{
    fetch_api, https_entry, iso_from_unix_seconds, parse_access_token, parse_api_usage,
    parse_retry_after, pick_proxy, proxy_label, proxy_url, resolve_proxy, scutil_https_proxy, status_error, unix_ms,
    Keychain, Limits,
};
use super::*;

const NOW_MS: u64 = 1_800_000_000_000;

fn window(percent: f64, resets_at: &str) -> Option<UsageWindow> {
    Some(UsageWindow {
        percent,
        resets_at: Some(resets_at.to_string()),
    })
}

#[test]
fn legacy_answer_reads_five_hour_and_seven_day() {
    let body = r#"{
        "five_hour": {"utilization": 42.0, "resets_at": "2026-11-06T12:00:00+00:00"},
        "seven_day": {"utilization": 17, "resets_at": "2026-11-10T00:00:00+00:00"},
        "seven_day_opus": null
    }"#;
    assert_eq!(
        parse_api_usage(body).unwrap(),
        Limits {
            five_hour: window(42.0, "2026-11-06T12:00:00+00:00"),
            seven_day: window(17.0, "2026-11-10T00:00:00+00:00"),
            reset_credits: Vec::new(),
        }
    );
}

#[test]
fn limits_array_wins_over_the_legacy_objects() {
    let body = r#"{
        "five_hour": {"utilization": 1, "resets_at": "old"},
        "seven_day": {"utilization": 2, "resets_at": "old"},
        "limits": [
            {"kind": "weekly_scoped", "percent": 99, "resets_at": "x", "scope": {"model": {"id": "opus"}}},
            {"kind": "session", "percent": 63.5, "resets_at": "s"},
            {"kind": "weekly_all", "utilization": 120, "resets_at": "w"}
        ]
    }"#;
    assert_eq!(
        parse_api_usage(body).unwrap(),
        Limits {
            five_hour: window(63.5, "s"),
            seven_day: window(100.0, "w"),
            reset_credits: Vec::new(),
        }
    );
}

#[test]
fn limits_array_without_a_window_falls_back_to_legacy() {
    let body =
        r#"{"limits": [{"kind": "session", "percent": 5}], "seven_day": {"utilization": 8}}"#;
    let limits = parse_api_usage(body).unwrap();
    assert_eq!(
        limits.five_hour,
        Some(UsageWindow {
            percent: 5.0,
            resets_at: None
        })
    );
    assert_eq!(
        limits.seven_day,
        Some(UsageWindow {
            percent: 8.0,
            resets_at: None
        })
    );
}

#[test]
fn answer_without_limits_is_invalid() {
    for body in ["not json", "{}", r#"{"five_hour": {"utilization": null}}"#] {
        assert_eq!(
            parse_api_usage(body).unwrap_err().kind,
            UsageErrorKind::InvalidResponse
        );
    }
}

#[test]
fn credentials_give_the_token_and_reject_expired_or_missing_ones() {
    let file = |expires: u64| {
        format!(
            r#"{{"claudeAiOauth": {{"accessToken": "tok", "refreshToken": "r", "expiresAt": {expires}}}}}"#
        )
    };
    assert_eq!(
        parse_access_token(&file(NOW_MS + 1), NOW_MS).unwrap(),
        "tok"
    );
    assert_eq!(
        parse_access_token(&file(NOW_MS - 1), NOW_MS)
            .unwrap_err()
            .kind,
        UsageErrorKind::TokenExpired
    );
    for text in ["{}", r#"{"claudeAiOauth": {"accessToken": ""}}"#, "oops"] {
        assert_eq!(
            parse_access_token(text, NOW_MS).unwrap_err().kind,
            UsageErrorKind::NoCredentials
        );
    }
}

#[test]
fn statuses_map_to_error_kinds() {
    assert!(status_error(200, None).is_none());
    assert_eq!(
        status_error(401, None).unwrap().kind,
        UsageErrorKind::LoginRequired
    );
    assert_eq!(
        status_error(403, None).unwrap().kind,
        UsageErrorKind::Forbidden
    );
    assert_eq!(status_error(302, None).unwrap().kind, UsageErrorKind::Http);
    assert_eq!(status_error(500, None).unwrap().kind, UsageErrorKind::Http);
    let limited = status_error(429, Some("120")).unwrap();
    assert_eq!(limited.kind, UsageErrorKind::RateLimited);
    assert_eq!(limited.retry_after, Some(Duration::from_secs(120)));
    assert_eq!(
        status_error(429, Some("Wed, 21 Oct 2026 07:28:00 GMT"))
            .unwrap()
            .retry_after,
        None
    );
    assert_eq!(parse_retry_after("999999"), Some(Duration::from_secs(3600)));
}

#[test]
fn proxy_comes_from_settings_then_env_then_windows_and_never_a_default() {
    let pick = |configured, env, system| pick_proxy(configured, env, system);
    assert_eq!(
        pick(Some(" http://10.0.0.1:8080 "), Some("http://env:1"), Some("sys:2")).as_deref(),
        Some("http://10.0.0.1:8080")
    );
    assert_eq!(pick(Some("  "), Some(" http://env:1 "), Some("sys:2")).as_deref(), Some("http://env:1"));
    assert_eq!(pick(None, Some(""), Some("127.0.0.1:7897")).as_deref(), Some("127.0.0.1:7897"));
    assert_eq!(pick(None, None, None), None);
    assert_eq!(pick(Some(""), Some(" "), None), None);
}

#[test]
fn windows_proxy_server_values_give_the_https_entry() {
    assert_eq!(https_entry("127.0.0.1:7897").as_deref(), Some("127.0.0.1:7897"));
    assert_eq!(https_entry("http=a:1;https=b:2;socks=c:3").as_deref(), Some("b:2"));
    assert_eq!(https_entry("HTTP=a:1;ftp=f:1").as_deref(), Some("a:1"));
    assert_eq!(https_entry("socks=c:3"), None);
    assert_eq!(https_entry("https=;http=a:1").as_deref(), Some("a:1"));
    assert_eq!(https_entry("  "), None);
}

#[test]
fn macos_system_proxy_prefers_the_enabled_https_entry() {
    let both = "<dictionary> {\n  HTTPEnable : 1\n  HTTPPort : 7890\n  HTTPProxy : 127.0.0.1\n  HTTPSEnable : 1\n  HTTPSPort : 7891\n  HTTPSProxy : 127.0.0.2\n}";
    assert_eq!(scutil_https_proxy(both).as_deref(), Some("http://127.0.0.2:7891"));
    let http_only = "  HTTPEnable : 1\n  HTTPPort : 8080\n  HTTPProxy : proxy.lan\n  HTTPSEnable : 0\n  HTTPSPort : 7891\n  HTTPSProxy : 127.0.0.2";
    assert_eq!(scutil_https_proxy(http_only).as_deref(), Some("http://proxy.lan:8080"));
    assert_eq!(scutil_https_proxy("  HTTPSEnable : 1\n  HTTPSPort : 7891"), None);
    assert_eq!(scutil_https_proxy("<dictionary> {\n  HTTPEnable : 0\n  HTTPSEnable : 0\n}"), None);
    assert_eq!(scutil_https_proxy(""), None);
}

#[test]
fn stale_fallback_reports_its_last_failure() {
    let error = UsageError { kind: UsageErrorKind::NoProxy, message: "no proxy".into() };
    let old = ClaudeUsage { updated_at: Some(1), ..ClaudeUsage::default() };
    assert_eq!(super::fallback::answer(None, Some(error.clone()), true), Some(ClaudeUsage { error: Some(error.clone()), ..ClaudeUsage::default() }));
    assert_eq!(super::fallback::answer(Some(old.clone()), Some(error.clone()), true), Some(ClaudeUsage { error: Some(error.clone()), ..old.clone() }));
    assert_eq!(super::fallback::answer(Some(old.clone()), Some(error), false), Some(old));
    assert_eq!(super::fallback::answer(None, None, true), None);
}

#[test]
fn only_http_proxies_are_accepted() {
    for raw in [
        "http://127.0.0.1:7897",
        "https://proxy.example:443",
        "127.0.0.1:7897",
    ] {
        assert!(proxy_url(raw).is_ok(), "{raw}");
    }
    for raw in [
        "socks5://127.0.0.1:1080",
        "socks://127.0.0.1:1080",
        "htps://127.0.0.1:7897",
        "http://",
        "file:///C:/x",
    ] {
        assert_eq!(
            proxy_url(raw).unwrap_err().kind,
            UsageErrorKind::Network,
            "{raw}"
        );
    }
    assert_eq!(proxy_url("127.0.0.1:7897").unwrap().scheme(), "http");
    let url = proxy_url("http://user:secret@10.0.0.1:8080").unwrap();
    assert_eq!(proxy_label(&url), "http://10.0.0.1:8080");
}

#[test]
fn numeric_reset_times_become_iso() {
    assert_eq!(iso_from_unix_seconds(0), "1970-01-01T00:00:00Z");
    assert_eq!(iso_from_unix_seconds(1_793_000_000), "2026-10-26T07:33:20Z");
    assert_eq!(iso_from_unix_seconds(951_825_600), "2000-02-29T12:00:00Z");
    let body = r#"{"five_hour": {"utilization": 1, "resets_at": 1793000000}, "seven_day": {"utilization": 2, "resets_at": 1793000000000}}"#;
    let limits = parse_api_usage(body).unwrap();
    assert_eq!(limits.five_hour, window(1.0, "2026-10-26T07:33:20Z"));
    assert_eq!(limits.seven_day, window(2.0, "2026-10-26T07:33:20Z"));
}

fn failure(kind: UsageErrorKind, retry_after: Option<Duration>) -> Result<Limits, FetchError> {
    Err(FetchError {
        kind,
        message: "m".into(),
        retry_after,
    })
}

fn ok() -> Result<Limits, FetchError> {
    Ok(Limits {
        five_hour: window(10.0, "r"),
        seven_day: None,
        reset_credits: Vec::new(),
    })
}

fn error_kind(state: &State) -> Option<UsageErrorKind> {
    state.usage.error.as_ref().map(|error| error.kind)
}

fn wait_after_request(state: &mut State, now: Instant) -> Duration {
    state.last_request = Some(now);
    wait_before_poll(state, now)
}

#[test]
fn a_given_up_check_takes_back_only_its_own_request_time() {
    let now = Instant::now();
    let before = Some(now - Duration::from_secs(300));
    let mut state = State { last_request: Some(now), ..State::default() };
    take_back_request(&mut state, now, before);
    assert_eq!(state.last_request, before);

    state.last_request = None;
    take_back_request(&mut state, now, before);
    assert_eq!(state.last_request, None, "the settings changed while the check ran");
    assert_eq!(wait_before_poll(&state, now), Duration::ZERO);

    let later = now + Duration::from_secs(5);
    state.last_request = Some(later);
    take_back_request(&mut state, now, before);
    assert_eq!(state.last_request, Some(later), "a newer check is not undone");
}

#[test]
fn failures_keep_the_last_numbers_and_back_off() {
    let now = Instant::now();
    let mut state = State::default();
    assert_eq!(wait_before_poll(&state, now), Duration::ZERO);
    apply(&mut state, ok(), NOW_MS, now);
    assert_eq!(state.usage.updated_at, Some(NOW_MS));
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(300)
    );
    assert_eq!(
        wait_before_poll(&state, now + Duration::from_secs(100)),
        Duration::from_secs(200)
    );

    apply(
        &mut state,
        failure(UsageErrorKind::LoginRequired, None),
        NOW_MS + 1,
        now,
    );
    assert_eq!(state.usage.five_hour, window(10.0, "r"));
    assert_eq!(state.usage.updated_at, Some(NOW_MS));
    assert_eq!(error_kind(&state), Some(UsageErrorKind::LoginRequired));
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(600)
    );

    for _ in 0..10 {
        apply(
            &mut state,
            failure(UsageErrorKind::Network, None),
            NOW_MS,
            now,
        );
    }
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(3600)
    );

    apply(&mut state, ok(), NOW_MS, now);
    assert_eq!(state.usage.error, None);
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(300)
    );
}

#[test]
fn local_failures_do_not_back_off() {
    let now = Instant::now();
    let mut state = State::default();
    for kind in [UsageErrorKind::TokenExpired, UsageErrorKind::NoCredentials, UsageErrorKind::NoProxy] {
        apply(&mut state, failure(kind, None), NOW_MS, now);
        assert_eq!(error_kind(&state), Some(kind));
    }
    assert_eq!(state.failures, 0);
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(300)
    );
    apply(
        &mut state,
        failure(UsageErrorKind::Network, None),
        NOW_MS,
        now,
    );
    apply(
        &mut state,
        failure(UsageErrorKind::TokenExpired, None),
        NOW_MS,
        now,
    );
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(300)
    );
}

#[test]
fn interval_is_clamped() {
    let now = Instant::now();
    let mut state = State::default();
    state.config.interval_minutes = u64::MAX;
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(120 * 60)
    );
    state.config.interval_minutes = 1;
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(300)
    );
}

#[test]
fn retry_after_sets_a_cooldown_longer_than_the_backoff() {
    let now = Instant::now();
    let mut state = State::default();
    apply(
        &mut state,
        failure(UsageErrorKind::RateLimited, Some(Duration::from_secs(1800))),
        NOW_MS,
        now,
    );
    assert_eq!(
        wait_after_request(&mut state, now),
        Duration::from_secs(1800)
    );
    assert_eq!(error_kind(&state), Some(UsageErrorKind::RateLimited));
}

#[test]
fn requests_are_gated_by_cooldown_and_manual_gap() {
    let now = Instant::now();
    let mut state = State::default();
    assert!(request_wait(&state, now, true).is_zero());
    state.last_request = Some(now);
    assert!(request_wait(&state, now + Duration::from_secs(1), false).is_zero());
    assert!(!request_wait(&state, now + Duration::from_secs(59), true).is_zero());
    assert!(request_wait(&state, now + Duration::from_secs(60), true).is_zero());
    state.cooldown_until = Some(now + Duration::from_secs(900));
    assert!(!request_wait(&state, now + Duration::from_secs(600), false).is_zero());
    assert!(request_wait(&state, now + Duration::from_secs(901), true).is_zero());
    assert_eq!(seconds_left(request_wait(&state, now + Duration::from_millis(500), true)), Some(900));
    assert_eq!(seconds_left(Duration::ZERO), None);
}

#[test]
#[ignore = "Calls api.anthropic.com with this account's Claude Code login through the proxy"]
fn live_usage_endpoint() {
    let now_ms = unix_ms(SystemTime::now());
    let limits = crate::claude_usage::block_on(fetch_api(resolve_proxy(None).as_deref(), Keychain::Read, now_ms))
        .unwrap_or_else(|error| panic!("{:?}: {}", error.kind, error.message));
    println!(
        "five_hour={:?} seven_day={:?}",
        limits.five_hour, limits.seven_day
    );
    assert!(limits.five_hour.is_some() || limits.seven_day.is_some());
}

#[test]
fn the_poller_asks_anthropic_only_when_switched_on() {
    use super::background::usage_config;
    let config = |value: serde_json::Value| value.as_object().cloned().unwrap();
    assert_eq!(usage_config(&serde_json::Map::new()), None);
    assert_eq!(usage_config(&config(serde_json::json!({ "askAnthropic": false, "proxy": "http://x" }))), None);
    let on = usage_config(&config(serde_json::json!({ "askAnthropic": true, "proxy": " http://10.0.0.1:8080 ", "intervalMinutes": 30 }))).unwrap();
    assert_eq!((on.proxy.as_deref(), on.interval_minutes), (Some("http://10.0.0.1:8080"), 30));
    let blank = usage_config(&config(serde_json::json!({ "askAnthropic": true, "proxy": "  ", "intervalMinutes": "soon" }))).unwrap();
    assert_eq!((blank.proxy, blank.interval_minutes), (None, 5));
}

#[test]
fn the_poller_is_the_background_listed_for_claude_usage() {
    use super::background::{PLUGIN_ID, POLLER};
    let catalog = crate::builtins::catalog();
    let usage = catalog.iter().find(|plugin| plugin.id == PLUGIN_ID).expect("claude-usage is a built-in plugin");
    assert_eq!(usage.background.as_deref(), Some(&[POLLER.to_owned()][..]));
}

#[test]
#[ignore = "Queries real local Antigravity, WorkBuddy and DSH accounts on this machine"]
fn live_antigravity_workbuddy_and_dsh_usage() {
    let agy = crate::claude_usage::block_on(super::antigravity::read(true, true));
    println!(
        "antigravity: source={:?} plan={:?} five_hour={:?} seven_day={:?} models={:?} error={:?}",
        agy.source, agy.plan, agy.five_hour, agy.seven_day, agy.models, agy.error
    );
    assert!(agy.error.is_none(), "antigravity error: {:?}", agy.error);
    assert!(agy.five_hour.is_some() || agy.seven_day.is_some());

    let wb = crate::claude_usage::block_on(super::workbuddy::read(true));
    println!("workbuddy: credits={:?} error={:?}", wb.credits, wb.error);
    assert!(wb.error.is_none(), "workbuddy error: {:?}", wb.error);
    assert!(wb.credits.is_some());

    let dsh = crate::claude_usage::block_on(super::dsh::read(true));
    println!("dsh: source={:?} available={:?} wallets={:?} error={:?}", dsh.source, dsh.available, dsh.wallets, dsh.error);
    assert!(dsh.error.is_none(), "dsh error: {:?}", dsh.error);
    assert!(!dsh.wallets.is_empty());
}

#[test]
fn the_stale_check_is_on_unless_turned_off() {
    let config = |value: serde_json::Value| value.as_object().cloned().unwrap();
    assert!(super::fallback::allowed(&config(serde_json::json!({}))));
    assert!(super::fallback::allowed(&config(serde_json::json!({ "askWhenStale": true }))));
    assert!(!super::fallback::allowed(&config(serde_json::json!({ "askWhenStale": false }))));
}

#[test]
fn no_proxy_stops_before_reading_the_login() {
    for keychain in [Keychain::Read, Keychain::Skip] {
        let error = crate::claude_usage::block_on(fetch_api(None, keychain, 0)).err();
        assert_eq!(error.map(|error| error.kind), Some(UsageErrorKind::NoProxy));
    }
}

#[test]
fn parses_cedar_ember_reset_grants_and_drops_malformed_block() {
    let valid = r#"{
        "five_hour": {"utilization": 50.0},
        "cedar_ember": {
            "eligible": true,
            "grants": [
                {"id": "fable_5_2", "resets_total": 2, "resets_left": 1, "ends_at": "2027-03-08T22:00:00Z"},
                {"id": "nov_full", "resets_total": 1, "resets_left": 1, "ends_at": "2026-12-10T22:00:00Z"},
                {"id": "spent", "resets_total": 1, "resets_left": 0, "ends_at": "2026-12-10T22:00:00Z"},
                {"id": "paused_one", "resets_total": 1, "resets_left": 1, "paused": true}
            ]
        }
    }"#;
    let parsed = parse_api_usage(valid).unwrap();
    assert_eq!(parsed.reset_credits.len(), 2);
    assert_eq!(parsed.reset_credits[0].id, "nov_full");
    assert_eq!(parsed.reset_credits[0].remaining, 1);
    assert_eq!(parsed.reset_credits[0].redeem_url.as_deref(), Some("https://clau.de/reset"));
    assert_eq!(parsed.reset_credits[1].id, "fable_5_2");

    let duplicate = r#"{
        "five_hour": {"utilization": 50.0},
        "cedar_ember": {
            "eligible": true,
            "grants": [
                {"id": "dup_1", "resets_total": 1, "resets_left": 1},
                {"id": "dup_1", "resets_total": 2, "resets_left": 1}
            ]
        }
    }"#;
    assert!(parse_api_usage(duplicate).unwrap().reset_credits.is_empty());

    let overflow = r#"{
        "five_hour": {"utilization": 50.0},
        "cedar_ember": {
            "eligible": true,
            "grants": [{"id": "bad", "resets_total": 1, "resets_left": 2}]
        }
    }"#;
    assert!(parse_api_usage(overflow).unwrap().reset_credits.is_empty());
}

#[test]
fn switching_off_during_a_check_lets_the_next_start_ask_at_once() {
    let now = Instant::now();
    let before = Some(now - Duration::from_secs(60));
    state().last_request = Some(now);
    stop();
    take_back_request(&mut state(), now, before);
    let wait = wait_before_poll(&state(), now);
    state().last_request = None;
    assert_eq!(wait, Duration::ZERO, "the numbers were cleared, so the old request time says nothing");
}

#[test]
fn a_restart_while_the_server_asked_to_wait_sleeps_until_then() {
    let now = Instant::now();
    let state = State { cooldown_until: Some(now + Duration::from_secs(900)), ..State::default() };
    assert_eq!(wait_before_poll(&state, now), Duration::from_secs(900));
    assert_eq!(wait_before_poll(&state, now + Duration::from_secs(901)), Duration::ZERO);
}
