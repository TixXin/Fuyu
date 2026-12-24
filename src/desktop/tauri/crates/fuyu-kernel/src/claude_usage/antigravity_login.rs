use std::{
    env,
    io::Read,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{mpsc, Mutex, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use serde_json::{json, Value};

use super::{
    antigravity::{empty, error, fill_week, gemini_dir, now_ms, parse_quota_summary, parse_token_json, read_bounded, QuotaWindows},
    background, cli, fallback, source, AgentUsage, UsageError, UsageErrorKind,
};
use crate::agent_status::{host_usage::read_usage_prefs, usage::{UsageSource, UsageWindow}};
use crate::system::{CommandExt, CREATE_NO_WINDOW};

const CLI_TOKEN: &str = "antigravity-cli/antigravity-oauth-token";
const TOKEN_FILES: [&str; 3] = ["jetski-standalone-oauth-token", CLI_TOKEN, "oauth_creds.json"];
const PROVIDER: &str = "antigravity";
const STATUS_TIMEOUT: Duration = Duration::from_secs(10);
const ANSWER_TIMEOUT: Duration = Duration::from_secs(30);
const LONGEST_ASK: Duration = Duration::from_secs(90);
const MANUAL_GAP: Duration = Duration::from_secs(60);
const KEPT_MS: i64 = 60 * 60_000;
const MAX_ANSWER_BYTES: u64 = 256 * 1024;

#[derive(Default)]
pub(super) struct Asked {
    last_try: Option<Instant>,
    failures: u32,
    asking: bool,
    answer: Option<(i64, QuotaWindows)>,
}

#[derive(Debug, PartialEq)]
pub(super) enum AgyReply {
    Answer(i64, QuotaWindows),
    Asking,
    Nothing,
}

static ASKED: Mutex<Asked> = Mutex::new(Asked { last_try: None, failures: 0, asking: false, answer: None });

impl Asked {
    pub(super) fn due(&self, now: Instant, manual: bool) -> bool {
        let gap = if manual { MANUAL_GAP } else { fallback::wait_after(self.failures.saturating_sub(1), None) };
        !self.still_asking(now) && self.last_try.is_none_or(|last| now.saturating_duration_since(last) >= gap)
    }

    fn still_asking(&self, now: Instant) -> bool {
        self.asking && self.last_try.is_some_and(|last| now.saturating_duration_since(last) < LONGEST_ASK)
    }

    pub(super) fn begin(&mut self, now: Instant) {
        self.last_try = Some(now);
        self.asking = true;
    }

    pub(super) fn reply(&self, now: Instant) -> AgyReply {
        match &self.answer {
            Some((at, windows)) => AgyReply::Answer(*at, windows.clone()),
            None if self.still_asking(now) => AgyReply::Asking,
            None => AgyReply::Nothing,
        }
    }

    pub(super) fn settle(&mut self, now_ms: i64, answer: Option<(i64, QuotaWindows)>) {
        self.asking = false;
        if answer.is_some() {
            self.failures = 0;
            self.answer = answer;
            return;
        }
        self.failures = self.failures.saturating_add(1);
        if self.answer.as_ref().is_some_and(|(at, _)| now_ms - at >= KEPT_MS) {
            self.answer = None;
        }
    }

    pub(super) fn week(&self, now_ms: i64) -> Option<UsageWindow> {
        let (_, windows) = self.answer.as_ref().filter(|(at, _)| now_ms - at < KEPT_MS)?;
        let week = windows.seven_day.clone()?;
        week.resets_at.is_none_or(|reset| reset > now_ms).then_some(week)
    }
}

pub(super) fn read_saved_token(now_ms: i64) -> Result<String, UsageError> {
    let dir = gemini_dir().ok_or_else(|| error(UsageErrorKind::NoCredentials, "User home directory is unknown."))?;
    saved_login(&dir, now_ms).map(|(token, _)| token)
}

pub(super) fn saved_login(dir: &Path, now_ms: i64) -> Result<(String, &'static str), UsageError> {
    let mut expired: Option<UsageError> = None;
    for name in TOKEN_FILES {
        let Some(text) = read_bounded(&dir.join(name)) else {
            continue;
        };
        match parse_token_json(&text, now_ms) {
            Ok(Some(token)) => return Ok((token, name)),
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

pub(super) fn kept(previous: Option<&AgentUsage>, reply: &AgyReply) -> Option<AgentUsage> {
    let good = previous.filter(|usage| usage.error.is_none());
    match reply {
        AgyReply::Answer(at, _) => good.filter(|usage| usage.updated_at > Some(*at)).cloned(),
        AgyReply::Asking => Some(good.cloned().unwrap_or_else(|| empty(UsageSource::AntigravityCloud))),
        AgyReply::Nothing => None,
    }
}

pub(super) fn ask_agy(manual: bool, shown: bool) -> AgyReply {
    if !may_ask_agy(shown) {
        return AgyReply::Nothing;
    }
    ask_in_background(manual);
    asked().reply(Instant::now())
}

pub(super) fn gemini_week(manual: bool, shown: bool) -> Option<UsageWindow> {
    if !uses_agys_login(now_ms()) || !may_ask_agy(shown) {
        return None;
    }
    ask_in_background(manual);
    asked().week(now_ms())
}

fn ask_in_background(manual: bool) {
    let now = Instant::now();
    let mut state = asked();
    if !state.due(now, manual) {
        return;
    }
    let started = thread::Builder::new().name("antigravity-agy".into()).spawn(|| {
        let answer = run_agy();
        let now = now_ms();
        let week = {
            let mut state = asked();
            state.settle(now, answer);
            state.week(now)
        };
        if let Some(week) = week.filter(|_| uses_agys_login(now)) {
            fill_week(week);
        }
    });
    if started.is_ok() {
        state.begin(now);
    }
}

fn asked() -> MutexGuard<'static, Asked> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn agy_dir() -> Option<PathBuf> {
    let dir = gemini_dir()?;
    (dir == super::home_dir()?.join(".gemini")).then_some(dir)
}

fn uses_agys_login(now_ms: i64) -> bool {
    agy_dir().is_some_and(|dir| saved_login(&dir, now_ms).is_ok_and(|(_, file)| file == CLI_TOKEN))
}

fn may_ask_agy(shown: bool) -> bool {
    agy_dir().is_some_and(|dir| dir.join(CLI_TOKEN).is_file()) && (shown || !hidden())
}

pub(super) fn hidden() -> bool {
    read_usage_prefs().0.hidden.iter().any(|hidden| hidden == PROVIDER)
}

fn run_agy() -> Option<(i64, QuotaWindows)> {
    let binary = crate::shell_hooks::current().find_command("agy")?;
    run(&binary, &["login", "--status"], STATUS_TIMEOUT)?;
    let answer = run(&binary, &["usage", "--output-format", "json"], ANSWER_TIMEOUT)?;
    let now = now_ms();
    parse_agy_usage(&answer, now).map(|windows| (now, windows))
}

fn run(binary: &Path, args: &[&str], timeout: Duration) -> Option<String> {
    let mut command = Command::new(binary);
    command
        .args(args)
        .env("AGY_CLI_DISABLE_AUTO_UPDATE", "true")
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
        receiver.recv_timeout(timeout).ok().flatten()
    });
    cli::finish(&mut child);
    let succeeded = child.try_wait().ok().flatten().is_some_and(|status| status.success());
    answer.filter(|_| succeeded)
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
                .filter(|bucket| !bucket["remaining_fraction"].is_null())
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
        assert_eq!(saved_login(&dir, now).unwrap_err().kind, UsageErrorKind::NoCredentials);
        fs::write(dir.join("oauth_creds.json"), format!(r#"{{"access_token":"old","expiry_date":{}}}"#, now - 1)).unwrap();
        assert_eq!(saved_login(&dir, now).unwrap_err().kind, UsageErrorKind::TokenExpired);
        fs::write(
            dir.join(CLI_TOKEN),
            r#"{"token":{"access_token":"agy","expiry":"2026-12-23T21:39:14.065569-08:00","expires_in":3599},"auth_method":"consumer"}"#,
        )
        .unwrap();
        assert_eq!(saved_login(&dir, now).unwrap(), ("agy".to_string(), CLI_TOKEN));
        assert_eq!(saved_login(&dir, now + 3_600_000).unwrap_err().kind, UsageErrorKind::TokenExpired);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn agy_does_not_answer_for_a_folder_it_does_not_read() {
        let dir = env::temp_dir().join(format!("fuyu-antigravity-other-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("antigravity-cli")).unwrap();
        fs::write(dir.join(CLI_TOKEN), r#"{"token":{"access_token":"other"}}"#).unwrap();
        crate::agent_status::config_dirs::with_test_overrides(&[(PROVIDER, &dir)], || {
            assert_eq!(gemini_dir().as_deref(), Some(dir.as_path()));
            assert!(!uses_agys_login(1) && !may_ask_agy(true));
            assert_eq!(ask_agy(true, true), AgyReply::Nothing);
        });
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
        asked.begin(start);
        asked.settle(1, Some((1, QuotaWindows::default())));
        assert!(!asked.due(start + minutes(14), false) && asked.due(start + minutes(15), false));
        assert!(!asked.due(start + Duration::from_secs(59), true) && asked.due(start + minutes(1), true));
        asked.settle(2, None);
        assert!(asked.answer.is_some());
        asked.settle(1 + KEPT_MS, None);
        assert_eq!(asked.answer, None);
        assert!(!asked.due(start + minutes(29), false) && asked.due(start + minutes(30), false));
        for _ in 0..10 {
            asked.settle(2, None);
        }
        assert!(asked.due(start + minutes(120), false));
    }

    #[test]
    fn a_running_question_is_not_repeated_and_leaves_the_last_answer_in_place() {
        let start = Instant::now();
        let mut asked = Asked::default();
        assert_eq!(asked.reply(start), AgyReply::Nothing);
        asked.begin(start);
        assert_eq!(asked.reply(start), AgyReply::Asking);
        assert!(!asked.due(start + Duration::from_secs(61), true));
        asked.settle(5, Some((5, QuotaWindows::default())));
        asked.begin(start);
        assert_eq!(asked.reply(start), AgyReply::Answer(5, QuotaWindows::default()));
        assert!(asked.due(start + LONGEST_ASK, true));
    }

    #[test]
    fn a_week_that_has_reset_is_not_shown_again() {
        let now = parse_timestamp_ms("2026-12-24T05:01:00Z").unwrap();
        let reset = parse_timestamp_ms("2026-12-27T03:17:54Z").unwrap();
        let mut asked = Asked::default();
        asked.settle(now, parse_agy_usage(ANSWER, now).map(|windows| (now, windows)));
        assert_eq!(asked.week(now + 1).map(|week| week.used), Some(75.0));
        assert_eq!(asked.week(now + KEPT_MS), None);
        asked.settle(reset, parse_agy_usage(ANSWER, now).map(|windows| (reset - 1, windows)));
        assert_eq!(asked.week(reset - 1).map(|week| week.used), Some(75.0));
        assert_eq!(asked.week(reset), None);
    }

    #[test]
    fn an_older_answer_does_not_replace_newer_numbers() {
        let usage = |at: i64| AgentUsage { updated_at: Some(at), ..empty(UsageSource::Antigravity) };
        let answer = AgyReply::Answer(9, QuotaWindows::default());
        assert_eq!(kept(Some(&usage(17)), &answer), Some(usage(17)));
        assert_eq!(kept(Some(&usage(8)), &answer), None);
        assert_eq!(kept(None, &answer), None);
        let failed = AgentUsage { error: Some(error(UsageErrorKind::Network, "m")), ..usage(17) };
        assert_eq!(kept(Some(&failed), &answer), None);
        assert_eq!(kept(Some(&usage(17)), &AgyReply::Asking), Some(usage(17)));
        assert_eq!(kept(None, &AgyReply::Asking), Some(empty(UsageSource::AntigravityCloud)));
        assert_eq!(kept(Some(&usage(17)), &AgyReply::Nothing), None);
    }

    #[test]
    fn a_window_agy_knows_nothing_about_is_left_out_instead_of_full() {
        let now = parse_timestamp_ms("2026-12-24T05:01:00Z").unwrap();
        let unknown = ANSWER.replace(r#""remaining_fraction":0.25,"#, "");
        let windows = parse_agy_usage(&unknown, now).unwrap();
        assert_eq!(windows.seven_day, None);
        assert_eq!(windows.five_hour.map(|window| window.used), Some(25.0));
        let empty = ANSWER.replace(r#""remaining_fraction":0.25,"#, r#""remaining_fraction":0,"#);
        assert_eq!(parse_agy_usage(&empty, now).unwrap().seven_day.map(|week| week.used), Some(100.0));
    }
}
