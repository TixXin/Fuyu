use std::{
    env,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::{mpsc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{
    antigravity::{error, fill_week, gemini_dir, now_ms, parse_quota_summary, parse_token_json, read_bounded, QuotaWindows},
    background, cli, fallback, source, UsageError, UsageErrorKind,
};
use crate::agent_status::usage::UsageWindow;
use crate::system::{CommandExt, CREATE_NO_WINDOW};

const CLI_TOKEN: &str = "antigravity-cli/antigravity-oauth-token";
const TOKEN_FILES: [&str; 3] = ["jetski-standalone-oauth-token", CLI_TOKEN, "oauth_creds.json"];
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);
const MANUAL_GAP: Duration = Duration::from_secs(60);
const KEPT_AFTER_FAILURE_MS: i64 = 60 * 60_000;
const MAX_ANSWER_BYTES: u64 = 256 * 1024;

#[derive(Default)]
pub(super) struct Asked {
    last_try: Option<Instant>,
    failures: u32,
    answer: Option<(i64, QuotaWindows)>,
}

static ASKED: Mutex<Asked> = Mutex::new(Asked { last_try: None, failures: 0, answer: None });

impl Asked {
    pub(super) fn due(&self, now: Instant, manual: bool) -> bool {
        let gap = if manual { MANUAL_GAP } else { fallback::wait_after(self.failures.saturating_sub(1), None) };
        self.last_try.is_none_or(|last| now.saturating_duration_since(last) >= gap)
    }

    pub(super) fn settle(&mut self, now: Instant, now_ms: i64, answer: Option<(i64, QuotaWindows)>) {
        self.last_try = Some(now);
        if answer.is_some() {
            self.failures = 0;
            self.answer = answer;
            return;
        }
        self.failures = self.failures.saturating_add(1);
        if self.answer.as_ref().is_some_and(|(at, _)| now_ms - at >= KEPT_AFTER_FAILURE_MS) {
            self.answer = None;
        }
    }

    fn week(&self) -> Option<UsageWindow> {
        self.answer.as_ref()?.1.seven_day.clone()
    }
}

pub(super) fn saved_token(dir: &Path, now_ms: i64) -> Result<String, UsageError> {
    let mut expired: Option<UsageError> = None;
    for name in TOKEN_FILES {
        let Some(text) = read_bounded(&dir.join(name)) else {
            continue;
        };
        match parse_token_json(&text, now_ms) {
            Ok(Some(token)) => return Ok(token),
            Ok(None) => {}
            Err(err) => expired = Some(err),
        }
    }
    Err(expired.unwrap_or_else(|| {
        error(
            UsageErrorKind::NoCredentials,
            "Antigravity is not running and has no saved login token.",
        )
    }))
}

pub(super) async fn ask_agy(manual: bool) -> Option<(i64, QuotaWindows)> {
    if !signed_in_to_agy() {
        return None;
    }
    let now = Instant::now();
    if asked().due(now, manual) {
        let answer = tokio::task::spawn_blocking(run_agy).await.ok().flatten();
        asked().settle(now, now_ms(), answer);
    }
    asked().answer.clone()
}

pub(super) fn gemini_week(manual: bool) -> Option<UsageWindow> {
    if !signed_in_to_agy() {
        return None;
    }
    let now = Instant::now();
    let mut state = asked();
    if state.due(now, manual) {
        let started = thread::Builder::new().name("antigravity-week".into()).spawn(move || {
            let answer = run_agy();
            asked().settle(now, now_ms(), answer);
            if let Some(week) = asked().week() {
                fill_week(week);
            }
        });
        if started.is_ok() {
            state.last_try = Some(now);
        }
    }
    state.week()
}

fn asked() -> MutexGuard<'static, Asked> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn signed_in_to_agy() -> bool {
    gemini_dir().is_some_and(|dir| dir.join(CLI_TOKEN).is_file())
}

fn run_agy() -> Option<(i64, QuotaWindows)> {
    let binary = crate::shell_hooks::current().find_command("agy")?;
    let mut command = Command::new(binary);
    command
        .args(["usage", "--output-format", "json"])
        .current_dir(env::temp_dir())
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW);
    let configured = crate::builtins::config(background::PLUGIN_ID)
        .get("proxy")
        .and_then(Value::as_str)
        .map(str::to_string);
    if env::var_os("HTTPS_PROXY").is_none() && env::var_os("https_proxy").is_none() {
        if let Some(proxy) = source::resolve_proxy(configured.as_deref()) {
            command.env("HTTPS_PROXY", proxy);
        }
    }
    let mut child = command.spawn().ok()?;
    let answer = child.stdout.take().and_then(|stdout| {
        let (sender, receiver) = mpsc::channel();
        thread::Builder::new()
            .name("antigravity-usage-cli".into())
            .spawn(move || {
                let mut text = String::new();
                let read = stdout.take(MAX_ANSWER_BYTES).read_to_string(&mut text);
                let _ = sender.send(read.ok().map(|_| text));
            })
            .ok()?;
        receiver.recv_timeout(ANSWER_TIMEOUT).ok().flatten()
    });
    cli::finish(&mut child);
    let now = now_ms();
    parse_agy_usage(&answer?, now).map(|windows| (now, windows))
}

pub(super) fn parse_agy_usage(text: &str, now: i64) -> Option<QuotaWindows> {
    let root = serde_json::from_str::<Value>(text.trim()).ok()?;
    let groups: Vec<Value> = root["command"]["data"]["groups"]
        .as_array()?
        .iter()
        .map(|group| {
            let buckets: Vec<Value> = group["buckets"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|bucket| {
                    json!({
                        "bucketId": bucket["id"],
                        "window": bucket["window"],
                        "remainingFraction": bucket["remaining_fraction"],
                        "resetTime": bucket["reset_time"],
                        "disabled": bucket["disabled"],
                    })
                })
                .collect();
            json!({ "buckets": buckets })
        })
        .collect();
    parse_quota_summary(&json!({ "groups": groups }).to_string(), now)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::agent_status::parse_timestamp_ms;

    const ANSWER: &str = r#"{"status":"SUCCESS","command":{"name":"usage","data":{"groups":[
        {"name":"Gemini Models","buckets":[
            {"id":"gemini-weekly","window":"weekly","remaining_fraction":0.25,"reset_time":"2026-12-27T03:17:54Z"},
            {"id":"gemini-5h","window":"5h","remaining_fraction":0.75,"reset_time":"2026-12-24T09:04:56Z"}]},
        {"name":"Claude and GPT models","buckets":[
            {"id":"3p-weekly","window":"weekly","remaining_fraction":0.5,"reset_time":"2026-12-27T05:40:48Z"},
            {"id":"3p-5h","window":"5h","remaining_fraction":1}]}]}}}"#;

    #[test]
    fn a_valid_agy_login_wins_over_an_expired_gemini_cli_one() {
        let dir = env::temp_dir().join(format!("fuyu-antigravity-login-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("antigravity-cli")).unwrap();
        let now = parse_timestamp_ms("2026-12-24T05:01:00Z").unwrap();
        assert_eq!(saved_token(&dir, now).unwrap_err().kind, UsageErrorKind::NoCredentials);
        fs::write(dir.join("oauth_creds.json"), format!(r#"{{"access_token":"old","expiry_date":{}}}"#, now - 1)).unwrap();
        assert_eq!(saved_token(&dir, now).unwrap_err().kind, UsageErrorKind::TokenExpired);
        fs::write(
            dir.join(CLI_TOKEN),
            r#"{"token":{"access_token":"agy","expiry":"2026-12-23T21:39:14.065569-08:00","expires_in":3599},"auth_method":"consumer"}"#,
        )
        .unwrap();
        assert_eq!(saved_token(&dir, now).unwrap(), "agy");
        assert_eq!(saved_token(&dir, now + 3_600_000).unwrap_err().kind, UsageErrorKind::TokenExpired);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn reads_the_quota_agy_prints() {
        let now = parse_timestamp_ms("2026-12-24T05:01:00Z").unwrap();
        let windows = parse_agy_usage(ANSWER, now).unwrap();
        let five_hour = windows.five_hour.unwrap();
        assert_eq!((five_hour.used, five_hour.resets_at), (25.0, parse_timestamp_ms("2026-12-24T09:04:56Z")));
        assert_eq!(windows.seven_day.map(|week| week.used), Some(75.0));
        assert_eq!(windows.models.iter().map(|model| (model.name.as_str(), model.used)).collect::<Vec<_>>(), [("3p5h", 0.0), ("3p7d", 50.0)]);
        assert_eq!(parse_agy_usage("Error: authentication required.", now), None);
        assert_eq!(parse_agy_usage(r#"{"status":"ERROR"}"#, now), None);
    }

    #[test]
    fn asks_agy_rarely_and_less_often_while_it_fails() {
        let minutes = |count: u64| Duration::from_secs(count * 60);
        let start = Instant::now();
        let mut asked = Asked::default();
        assert!(asked.due(start, false));
        asked.settle(start, 1, Some((1, QuotaWindows::default())));
        assert!(!asked.due(start + minutes(14), false) && asked.due(start + minutes(15), false));
        assert!(!asked.due(start + Duration::from_secs(59), true) && asked.due(start + minutes(1), true));
        asked.settle(start, 2, None);
        assert!(asked.answer.is_some());
        asked.settle(start, 1 + KEPT_AFTER_FAILURE_MS, None);
        assert_eq!(asked.answer, None);
        assert!(!asked.due(start + minutes(29), false) && asked.due(start + minutes(30), false));
        for _ in 0..10 {
            asked.settle(start, 2, None);
        }
        assert!(asked.due(start + minutes(120), false));
    }
}
