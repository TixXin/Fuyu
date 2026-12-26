use std::{
    fs,
    sync::Mutex,
    time::{Duration, Instant, SystemTime},
};

use super::{answer, bundled, request};
use crate::claude_usage::{
    cached,
    fallback::{auto_wait, begin, idle, lock, manual_wait, pick, query, Fallback, Login},
    source::{FetchError, Limits},
    UsageError, UsageErrorKind, UsageWindow,
};

fn success(rate_limits: &str) -> String {
    format!(
        r#"{{"type":"control_response","response":{{"subtype":"success","request_id":"fuyu-usage","response":{{"session":null,"subscription_type":"max","rate_limits_available":true,"rate_limits":{rate_limits},"behaviors":null}}}}}}"#
    )
}

const LIMITS: &str = r#"{"five_hour":{"utilization":12,"resets_at":"2026-11-26T06:40:00.293953+00:00"},"seven_day":{"utilization":0,"resets_at":"2026-12-03T04:00:00.293974+00:00"},"limits":[{"kind":"session","percent":12,"resets_at":"2026-11-26T06:39:59+00:00"},{"kind":"weekly_all","percent":0,"resets_at":"2026-12-03T03:59:59+00:00"}]}"#;

#[test]
fn the_request_asks_for_usage_without_behaviors() {
    let value: serde_json::Value = serde_json::from_str(&request()).unwrap();
    assert_eq!(value["type"], "control_request");
    assert_eq!(value["request"]["subtype"], "get_usage");
    assert_eq!(value["request"]["skip_behaviors"], true);
}

#[test]
fn the_usage_answer_gives_the_five_hour_and_seven_day_windows() {
    let limits = answer(&success(LIMITS)).unwrap().unwrap();
    assert_eq!(limits.five_hour.map(|window| window.percent), Some(12.0));
    assert_eq!(limits.seven_day.map(|window| window.percent), Some(0.0));
}

#[test]
fn other_lines_and_other_requests_are_skipped() {
    assert!(answer(r#"{"type":"system","subtype":"hook_started","hook_event":"SessionStart"}"#).is_none());
    assert!(answer(&success(LIMITS).replace("fuyu-usage", "someone-else")).is_none());
    assert!(answer("not json").is_none());
}

#[test]
fn a_refusal_or_missing_limits_is_an_error_not_an_empty_reading() {
    let refused = r#"{"type":"control_response","response":{"subtype":"error","request_id":"fuyu-usage","error":"Unknown request subtype: get_usage"}}"#;
    let error = answer(refused).unwrap().unwrap_err();
    assert_eq!(error.kind, UsageErrorKind::InvalidResponse);
    assert!(error.message.contains("Unknown request subtype"));
}

#[test]
fn signed_out_and_unreachable_are_told_apart() {
    let unreachable = success("null");
    let signed_out = unreachable.replace(r#""rate_limits_available":true"#, r#""rate_limits_available":false"#);
    assert_eq!(answer(&unreachable).unwrap().unwrap_err().kind, UsageErrorKind::Network);
    assert_eq!(answer(&signed_out).unwrap().unwrap_err().kind, UsageErrorKind::NoCredentials);
}

#[test]
fn signing_in_ends_the_wait_after_a_signed_out_answer() {
    let now = Instant::now();
    let later = Login { credentials_changed_at: Some(SystemTime::UNIX_EPOCH), account: None };
    let waiting = |kind| Fallback {
        next_try: Some(now + Duration::from_secs(7200)),
        last_try: Some(now),
        failures: 4,
        error: Some(UsageError { kind, message: String::new() }),
        ..Fallback::default()
    };
    let mut signed_out = waiting(UsageErrorKind::NoCredentials);
    assert!(!auto_wait(&signed_out, now, &Login::default()).is_zero());
    assert!(!manual_wait(&signed_out, now, &Login::default()).is_zero());
    assert!(auto_wait(&signed_out, now, &later).is_zero());
    assert!(manual_wait(&signed_out, now, &later).is_zero());
    assert!(auto_wait(&signed_out, now, &Login { account: Some("me".into()), ..Login::default() }).is_zero());
    assert!(!auto_wait(&waiting(UsageErrorKind::RateLimited), now, &later).is_zero());
    drop(begin(&mut signed_out, now, later));
    assert_eq!(signed_out.failures, 0);
}

#[test]
fn asking_by_hand_skips_the_long_wait_and_says_how_long_the_short_one_is() {
    let now = Instant::now();
    let same = Login::default();
    let state = Fallback {
        next_try: Some(now + Duration::from_secs(7200)),
        last_try: Some(now),
        failures: 4,
        error: Some(UsageError { kind: UsageErrorKind::NoCredentials, message: String::new() }),
        ..Fallback::default()
    };
    assert_eq!(manual_wait(&state, now + Duration::from_secs(18), &same), Duration::from_secs(42));
    assert_eq!(manual_wait(&state, now + Duration::from_secs(60), &same), Duration::ZERO);
    assert_eq!(auto_wait(&state, now + Duration::from_secs(60), &same), Duration::from_secs(7140));
}

#[test]
fn asking_again_while_a_check_runs_waits_for_its_answer() {
    let shared: &'static Mutex<Fallback> = Box::leak(Box::default());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = || lock(shared).turn.running().is_some();
    let (answer, answered) = tokio::sync::oneshot::channel();
    let first = runtime.spawn(query(shared, Login::default(), auto_wait, |_| async move { answered.await.unwrap() }));
    while !running() {
        std::thread::yield_now();
    }
    let second = runtime.spawn(query(shared, Login::default(), manual_wait, |_| async { panic!("asked twice") }));
    std::thread::sleep(Duration::from_millis(50));
    assert!(!second.is_finished());
    assert!(!idle(&lock(shared), Instant::now() + Duration::from_secs(86_400), &Login::default()));
    answer.send(Ok(Limits { five_hour: Some(UsageWindow { percent: 7.0, resets_at: None }), ..Limits::default() })).unwrap();
    assert_eq!(runtime.block_on(second).unwrap(), Duration::ZERO);
    assert!(lock(shared).usage.as_ref().is_some_and(|usage| usage.five_hour.is_some()));
    runtime.block_on(first).unwrap();
    assert!(!running());
    assert!(!idle(&lock(shared), Instant::now(), &Login::default()));
    assert!(idle(&lock(shared), Instant::now() + Duration::from_secs(15 * 60), &Login::default()));
}

#[test]
fn a_check_that_was_given_up_does_not_hold_back_the_next_one() {
    let shared: &'static Mutex<Fallback> = Box::leak(Box::default());
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let running = || lock(shared).turn.running().is_some();
    let signed_in = || Login { account: Some("me".into()), ..Login::default() };
    let waits: [fn(&Fallback, Instant, &Login) -> Duration; 2] = [manual_wait, auto_wait];
    for (wait, login) in waits.into_iter().flat_map(|wait| [(wait, Login::default()), (wait, signed_in())]) {
        *lock(shared) = Fallback {
            next_try: (login != Login::default()).then(|| Instant::now() + Duration::from_secs(7200)),
            failures: 4,
            error: Some(UsageError { kind: UsageErrorKind::NoCredentials, message: String::new() }),
            ..Fallback::default()
        };
        let given_up = runtime.spawn(query(shared, login.clone(), wait, |_| std::future::pending()));
        while !running() {
            std::thread::yield_now();
        }
        given_up.abort();
        assert!(runtime.block_on(given_up).is_err());
        assert_eq!((running(), lock(shared).failures), (false, 4));

        let answer = Limits { five_hour: Some(UsageWindow { percent: 7.0, resets_at: None }), ..Limits::default() };
        assert_eq!(runtime.block_on(query(shared, login, wait, |_| async { Ok(answer) })), Duration::ZERO);
        let state = lock(shared);
        assert!(state.usage.is_some() && state.error.is_none() && state.last_try.is_some());
    }
}

#[test]
fn the_newest_bundled_claude_code_is_found_in_every_desktop_data_folder() {
    let home = std::env::temp_dir().join(format!("fuyu-claude-bundled-{}", std::process::id()));
    let _ = fs::remove_dir_all(&home);
    let name = if cfg!(windows) { "claude.exe" } else { "claude" };
    let add = |root: &std::path::Path, version: &str, inner: &str| {
        let dir = root.join("claude-code").join(version).join(inner);
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join(name), "").unwrap();
        dir.join(name)
    };
    let local = home.join("AppData").join("Local");
    let installer = crate::agent_status::claude_desktop_dirs(&home)[0].clone();
    assert_eq!(bundled(&home), None);
    let plain = add(&installer, "2.1.99", "aaa");
    fs::create_dir_all(installer.join("claude-code").join("staging")).unwrap();
    assert_eq!(bundled(&home), Some(plain));
    let package = local.join("Packages").join("Claude_pzs8sxrjxfjjc").join("LocalCache").join("Roaming").join("Claude");
    let packaged = add(&package, "2.1.331", "5cdc5c10ac5c/claude.app/Contents/MacOS");
    assert_eq!(bundled(&home), Some(packaged.clone()));
    let moved = add(&local.join("Claude-Data").join("claude_pzs8sxrjxfjjc"), "2.1.354", "3c0bcad9fa80");
    assert_eq!(bundled(&home), Some(moved.clone()));
    fs::remove_file(moved).unwrap();
    assert_eq!(bundled(&home), Some(packaged));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn claude_codes_cached_usage_counts_only_for_the_signed_in_account() {
    let config = |owner: &str| {
        serde_json::json!({
            "oauthAccount": { "accountUuid": "me" },
            "cachedUsageUtilization": {
                "fetchedAtMs": 1_795_545_064_159_u64,
                "accountUuid": owner,
                "utilization": serde_json::from_str::<serde_json::Value>(LIMITS).unwrap(),
            }
        })
    };
    let usage = cached::parse(&config("me")).unwrap();
    assert_eq!(usage.updated_at, Some(1_795_545_064_159));
    assert_eq!(usage.five_hour.map(|window| window.percent), Some(12.0));
    assert!(cached::parse(&config("someone-else")).is_none());
    assert!(cached::parse(&serde_json::json!({ "oauthAccount": { "accountUuid": "me" } })).is_none());
}

#[test]
fn a_cli_failure_is_shown_when_the_api_could_not_even_try() {
    let limits = || Limits { five_hour: Some(UsageWindow { percent: 5.0, resets_at: None }), seven_day: None, reset_credits: Vec::new() };
    let cli = || Some(FetchError::new(UsageErrorKind::Network, "cli timed out"));
    let local = FetchError::new(UsageErrorKind::NoCredentials, "keychain skipped");
    let remote = FetchError::new(UsageErrorKind::RateLimited, "429");
    assert_eq!(pick(cli(), Ok(limits())), Ok(limits()));
    assert_eq!(pick(cli(), Err(local)).unwrap_err().message, "cli timed out");
    assert_eq!(pick(cli(), Err(remote)).unwrap_err().kind, UsageErrorKind::RateLimited);
    assert_eq!(pick(None, Err(FetchError::new(UsageErrorKind::NoProxy, "no proxy"))).unwrap_err().kind, UsageErrorKind::NoProxy);
}

#[test]
#[ignore = "needs Claude Code installed and signed in with a Claude plan on this machine"]
fn the_installed_claude_code_answers_with_live_usage() {
    let home = crate::claude_usage::home_dir().unwrap();
    let limits = super::fetch(&home, None).expect("no Claude Code found").expect("Claude Code did not answer");
    assert!(limits.five_hour.is_some() || limits.seven_day.is_some());
}
