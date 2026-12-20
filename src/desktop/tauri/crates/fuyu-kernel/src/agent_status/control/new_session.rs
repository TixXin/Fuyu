use std::{
    env,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;

use crate::{
    agent_status::{
        command_flags::{CommandExt, CREATE_NO_WINDOW},
        session_records, transcript,
    },
    plugin_kernel::mobile_new_session_grants::{
        clean_device_id, clip_display_name, display_path_for_phone, generate_uuid_v4, text_sha256_prefix,
        verify_allowed_dir_for_launch, MobileNewSessionStore, NewSessionLogEntry, NewSessionPermissionCap,
        MAX_RUNNING, MIN_INTERVAL_MS, PER_DAY, PER_TEN_MINUTES, SUPPORTED_AGENTS,
    },
};

use super::{
    cli_stdin, interrupt,
    l1::{sanitize_prompt_text, ControlDirs},
    validate_terminal_text, MAX_PROMPT_BYTES,
};

const CLAUDE_EFFORTS: &[&str] = &["low", "medium", "high", "max"];
const WAIT_TIMEOUT: Duration = Duration::from_secs(10);
const WAIT_POLL: Duration = Duration::from_millis(150);
const MAX_CLIENT_ID_CHARS: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionDirOption {
    pub id: String,
    pub label: String,
    pub path: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionAgentOption {
    pub provider: String,
    pub permission_modes: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub effort_options: Option<Vec<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionLimits {
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub min_interval_ms: i64,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub per_ten_minutes: usize,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub per_day: usize,
    #[cfg_attr(feature = "ts-rs", ts(type = "number"))]
    pub max_running: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct NewSessionOptionsResult {
    pub allowed: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub dirs: Option<Vec<NewSessionDirOption>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub agents: Option<Vec<NewSessionAgentOption>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub limits: Option<NewSessionLimits>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartSessionRequest {
    pub device_id: String,
    pub paired_name: String,
    pub dir_id: String,
    pub provider: String,
    pub text: String,
    pub permission_mode: Option<String>,
    pub effort: Option<String>,
    pub client_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(feature = "ts-rs", derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub struct StartSessionResult {
    pub accepted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub provider: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub session_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub pending: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub error_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub message: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional, type = "number"))]
    pub retry_after_ms: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub dir_label: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpawnOutcome {
    Ready,
    Pending,
}

impl StartSessionResult {
    fn rejected(error_code: &str, message: &str, retry_after_ms: Option<i64>) -> Self {
        Self {
            accepted: false,
            provider: None,
            session_id: None,
            pending: None,
            error_code: Some(error_code.to_owned()),
            message: Some(message.to_owned()),
            retry_after_ms,
            dir_label: None,
        }
    }

    fn accepted(provider: String, session_id: String, pending: bool, dir_label: Option<String>) -> Self {
        Self {
            accepted: true,
            provider: Some(provider),
            session_id: Some(session_id),
            pending: pending.then_some(true),
            error_code: None,
            message: None,
            retry_after_ms: None,
            dir_label,
        }
    }
}

pub fn find_strict_cli_binary(home_dir: &Path, name: &str) -> Option<PathBuf> {
    let candidates: Vec<&str> = if cfg!(windows) {
        match name {
            "claude" => vec!["claude.exe"],
            _ => return None,
        }
    } else {
        match name {
            "claude" => vec!["claude"],
            _ => return None,
        }
    };
    let mut dirs: Vec<PathBuf> = env::var_os("PATH")
        .into_iter()
        .flat_map(|value| env::split_paths(&value).collect::<Vec<_>>())
        .collect();
    if cfg!(not(windows)) {
        dirs.push(home_dir.join(".local").join("bin"));
        dirs.push(PathBuf::from("/opt/homebrew/bin"));
        dirs.push(PathBuf::from("/usr/local/bin"));
    }
    for dir in dirs {
        for candidate in &candidates {
            let path = dir.join(candidate);
            if is_executable_file(&path) {
                return Some(path);
            }
        }
    }
    None
}

#[cfg(unix)]
fn is_executable_file(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
}

#[cfg(not(unix))]
fn is_executable_file(path: &Path) -> bool {
    path.is_file()
        && path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}

pub fn is_valid_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (index, byte) in bytes.iter().enumerate() {
        if matches!(index, 8 | 13 | 18 | 23) {
            if *byte != b'-' {
                return false;
            }
        } else if !byte.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

pub fn is_valid_client_id(value: &str) -> bool {
    let trimmed = value.trim();
    !trimmed.is_empty()
        && trimmed.len() <= MAX_CLIENT_ID_CHARS
        && !trimmed.chars().any(|ch| ch.is_control())
}

pub fn build_claude_new_session_args(
    session_id: &str,
    permission_mode: &str,
    effort: Option<&str>,
    cap: NewSessionPermissionCap,
) -> Result<Vec<String>, &'static str> {
    if !is_valid_uuid(session_id) {
        return Err("BAD_PARAMS");
    }
    if !cap.allows(permission_mode) {
        return Err("PERMISSION_MODE_NOT_ALLOWED");
    }
    let mut args = vec![
        "-p".to_owned(),
        "--session-id".to_owned(),
        session_id.to_owned(),
        "--output-format".to_owned(),
        "stream-json".to_owned(),
        "--verbose".to_owned(),
        "--include-partial-messages".to_owned(),
        "--permission-mode".to_owned(),
        permission_mode.to_owned(),
    ];
    if let Some(raw_effort) = effort.map(str::trim).filter(|value| !value.is_empty()) {
        let lower = raw_effort.to_ascii_lowercase();
        if !CLAUDE_EFFORTS.contains(&lower.as_str()) {
            return Err("BAD_PARAMS");
        }
        args.push("--effort".to_owned());
        args.push(lower);
    }
    Ok(args)
}

pub fn new_session_options_in(
    store: &MobileNewSessionStore,
    home_dir: &Path,
    app_dir: &Path,
    device_id: &str,
) -> NewSessionOptionsResult {
    new_session_options_with(store, home_dir, app_dir, device_id, find_strict_cli_binary)
}

pub fn new_session_options_with(
    store: &MobileNewSessionStore,
    home_dir: &Path,
    app_dir: &Path,
    device_id: &str,
    find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
) -> NewSessionOptionsResult {
    let denied = NewSessionOptionsResult {
        allowed: false,
        dirs: None,
        agents: None,
        limits: None,
    };
    let grant = store.grant();
    if !grant.enabled || !store.is_device_allowed(device_id) {
        return denied;
    }
    let dirs: Vec<NewSessionDirOption> = grant
        .dirs
        .iter()
        .filter_map(|dir| {
            let canonical = verify_allowed_dir_for_launch(dir, home_dir, app_dir).ok()?;
            Some(NewSessionDirOption {
                id: dir.id.clone(),
                label: dir.label.clone(),
                path: display_path_for_phone(&canonical, home_dir),
            })
        })
        .collect();
    if dirs.is_empty() {
        return denied;
    }
    let permission_modes: Vec<String> = grant
        .max_permission_mode
        .allowed_modes()
        .iter()
        .map(|mode| (*mode).to_owned())
        .collect();
    let effort_options: Vec<String> = CLAUDE_EFFORTS.iter().map(|item| (*item).to_owned()).collect();
    let agents: Vec<NewSessionAgentOption> = grant
        .agents
        .iter()
        .filter(|provider| SUPPORTED_AGENTS.contains(&provider.as_str()))
        .filter(|provider| provider.as_str() == "claudeCode" && find_cli(home_dir, "claude").is_some())
        .map(|provider| NewSessionAgentOption {
            provider: provider.clone(),
            permission_modes: permission_modes.clone(),
            effort_options: Some(effort_options.clone()),
        })
        .collect();
    if agents.is_empty() {
        return denied;
    }
    NewSessionOptionsResult {
        allowed: true,
        dirs: Some(dirs),
        agents: Some(agents),
        limits: Some(NewSessionLimits {
            min_interval_ms: MIN_INTERVAL_MS,
            per_ten_minutes: PER_TEN_MINUTES,
            per_day: PER_DAY,
            max_running: MAX_RUNNING,
        }),
    }
}

pub fn start_session_in(
    store: &mut MobileNewSessionStore,
    dirs: ControlDirs<'_>,
    req: StartSessionRequest,
    now_ms: i64,
) -> StartSessionResult {
    let running = interrupt::running_mobile_new_session_count();
    start_session_with(
        store,
        dirs,
        req,
        running,
        now_ms,
        find_strict_cli_binary,
        |cli, cwd, args, provider, session_id, stdin_text| {
            spawn_and_wait_claude(dirs, cli, cwd, args, provider, session_id, stdin_text)
        },
    )
}

pub fn start_session_with(
    store: &mut MobileNewSessionStore,
    dirs: ControlDirs<'_>,
    req: StartSessionRequest,
    running_count: usize,
    now_ms: i64,
    find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
    mut spawn_and_wait: impl FnMut(&Path, &Path, &[String], &str, &str, String) -> Result<SpawnOutcome, String>,
) -> StartSessionResult {
    let Some(device_id) = clean_device_id(&req.device_id) else {
        return StartSessionResult::rejected("BAD_PARAMS", "deviceId is required", None);
    };
    let client_id = req.client_id.trim().to_owned();
    if !is_valid_client_id(&client_id) {
        return StartSessionResult::rejected("BAD_PARAMS", "clientId must be a non-empty string up to 64 characters", None);
    }
    let paired_name = clip_display_name(&req.paired_name);
    let provider = req.provider.trim().to_owned();
    let dir_id = req.dir_id.trim().to_owned();
    let permission_mode = req
        .permission_mode
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .unwrap_or("default")
        .to_owned();
    let text_bytes = req.text.len();
    let text_hash = text_sha256_prefix(&req.text);

    let record_failure = |store: &mut MobileNewSessionStore, dir_label: String, dir_path: String, code: &str, retry_after_ms: Option<i64>, counts: bool| {
        store.record_attempt(
            NewSessionLogEntry {
                at: now_ms,
                device_id: device_id.clone(),
                paired_name: paired_name.clone(),
                dir_id: dir_id.clone(),
                dir_label,
                dir_path,
                provider: provider.clone(),
                permission_mode: permission_mode.clone(),
                session_id: None,
                accepted: false,
                pending: false,
                error_code: Some(code.to_owned()),
                retry_after_ms,
                text_bytes,
                text_sha256_prefix: text_hash.clone(),
                client_id: client_id.clone(),
            },
            counts,
        );
    };

    if !store.grant().enabled {
        record_failure(store, String::new(), String::new(), "NEW_SESSION_NOT_ALLOWED", None, false);
        return StartSessionResult::rejected(
            "NEW_SESSION_NOT_ALLOWED",
            "Starting new AI sessions from a phone is turned off on this computer.",
            None,
        );
    }
    if !store.is_device_allowed(&device_id) {
        record_failure(store, String::new(), String::new(), "DEVICE_NOT_ALLOWED", None, false);
        return StartSessionResult::rejected(
            "DEVICE_NOT_ALLOWED",
            "This phone is not allowed to start new AI sessions on this computer.",
            None,
        );
    }
    if let Some(previous) = store.find_idempotent(&device_id, &client_id, now_ms) {
        if let Some(session_id) = previous.session_id.clone() {
            return StartSessionResult::accepted(
                previous.provider.clone(),
                session_id,
                previous.pending,
                Some(previous.dir_label.clone()),
            );
        }
    }
    if text_bytes > MAX_PROMPT_BYTES || validate_terminal_text(&req.text).is_err() {
        record_failure(store, String::new(), String::new(), "BAD_TEXT", None, false);
        return StartSessionResult::rejected(
            "BAD_TEXT",
            "The first message must be non-empty, within 32 KB, and free of control characters.",
            None,
        );
    }
    let Some(stored_dir) = store.find_dir(&dir_id).cloned() else {
        record_failure(store, String::new(), String::new(), "DIR_NOT_ALLOWED", None, false);
        return StartSessionResult::rejected(
            "DIR_NOT_ALLOWED",
            "This folder is not in the allowed list on the computer.",
            None,
        );
    };
    let canonical_dir = match verify_allowed_dir_for_launch(&stored_dir, dirs.home, dirs.app) {
        Ok(path) => path,
        Err(code) => {
            record_failure(store, stored_dir.label.clone(), stored_dir.path.clone(), code, None, false);
            let message = match code {
                "DIR_GONE" => "This folder no longer exists on the computer.",
                "DIR_NOT_TRUSTED" => "Open this folder once in Claude Code on the computer and accept the workspace trust prompt.",
                _ => "This folder changed or points somewhere else and was rejected for safety.",
            };
            return StartSessionResult::rejected(code, message, None);
        }
    };
    if !SUPPORTED_AGENTS.contains(&provider.as_str()) || !store.grant().agents.iter().any(|item| item == &provider) {
        record_failure(store, stored_dir.label.clone(), stored_dir.path.clone(), "AGENT_NOT_ALLOWED", None, false);
        return StartSessionResult::rejected(
            "AGENT_NOT_ALLOWED",
            "This agent is not allowed to start from a phone on this computer.",
            None,
        );
    }
    let Some(cli) = find_cli(dirs.home, "claude") else {
        record_failure(store, stored_dir.label.clone(), stored_dir.path.clone(), "AGENT_NOT_INSTALLED", None, false);
        return StartSessionResult::rejected(
            "AGENT_NOT_INSTALLED",
            "Claude Code could not be found on this computer.",
            None,
        );
    };
    let cap = store.grant().max_permission_mode;
    let session_id = match generate_uuid_v4() {
        Ok(id) => id,
        Err(error) => {
            record_failure(store, stored_dir.label.clone(), stored_dir.path.clone(), "SPAWN_FAILED", None, false);
            return StartSessionResult::rejected("SPAWN_FAILED", &error, None);
        }
    };
    let args = match build_claude_new_session_args(&session_id, &permission_mode, req.effort.as_deref(), cap) {
        Ok(args) => args,
        Err(code) => {
            record_failure(store, stored_dir.label.clone(), stored_dir.path.clone(), code, None, false);
            let message = if code == "PERMISSION_MODE_NOT_ALLOWED" {
                "The requested permission mode exceeds the computer's limit."
            } else {
                "Invalid effort option."
            };
            return StartSessionResult::rejected(code, message, None);
        }
    };
    if let Err(hit) = store.check_rate_limit(&device_id, running_count, now_ms) {
        record_failure(
            store,
            stored_dir.label.clone(),
            stored_dir.path.clone(),
            hit.code,
            Some(hit.retry_after_ms),
            false,
        );
        let message = if hit.code == "TOO_MANY_RUNNING" {
            "Too many phone-started sessions are already running on this computer."
        } else {
            "Too many new sessions started recently. Try again shortly."
        };
        return StartSessionResult::rejected(hit.code, message, Some(hit.retry_after_ms));
    }

    let stdin_text = sanitize_prompt_text(&req.text);
    let canonical_str = canonical_dir.to_string_lossy().to_string();
    match spawn_and_wait(&cli, &canonical_dir, &args, &provider, &session_id, stdin_text) {
        Ok(outcome) => {
            let pending = outcome == SpawnOutcome::Pending;
            store.record_attempt(
                NewSessionLogEntry {
                    at: now_ms,
                    device_id,
                    paired_name,
                    dir_id,
                    dir_label: stored_dir.label.clone(),
                    dir_path: canonical_str,
                    provider: provider.clone(),
                    permission_mode,
                    session_id: Some(session_id.clone()),
                    accepted: true,
                    pending,
                    error_code: None,
                    retry_after_ms: None,
                    text_bytes,
                    text_sha256_prefix: text_hash,
                    client_id,
                },
                true,
            );
            StartSessionResult::accepted(provider, session_id, pending, Some(stored_dir.label))
        }
        Err(reason) => {
            record_failure(store, stored_dir.label.clone(), canonical_str, "SPAWN_FAILED", None, true);
            StartSessionResult::rejected("SPAWN_FAILED", &reason, None)
        }
    }
}

fn session_visible(dirs: ControlDirs<'_>, provider: &str, session_id: &str) -> bool {
    transcript::has_transcript(dirs.home, dirs.agent, provider, session_id)
        || session_records::read(dirs.app, session_id).is_some()
}

fn spawn_and_wait_claude(
    dirs: ControlDirs<'_>,
    cli: &Path,
    cwd: &Path,
    args: &[String],
    provider: &str,
    session_id: &str,
    stdin_text: String,
) -> Result<SpawnOutcome, String> {
    let mut cmd = Command::new(cli);
    cmd.args(args)
        .current_dir(cwd)
        .creation_flags(CREATE_NO_WINDOW)
        .env("FUYU_STARTED_BY", "mobile")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut cmd, 0);

    let mut child = cmd.spawn().map_err(|error| format!("Could not start Claude Code: {error}"))?;
    cli_stdin::feed(&mut child, stdin_text);
    if let Some(stdout) = child.stdout.take() {
        transcript::start_relay(provider, session_id, stdout);
    }

    let deadline = Instant::now() + WAIT_TIMEOUT;
    loop {
        if session_visible(dirs, provider, session_id) {
            if matches!(child.try_wait(), Ok(None)) {
                interrupt::track_mobile_new_session(provider, session_id, child);
            }
            return Ok(SpawnOutcome::Ready);
        }
        match child.try_wait() {
            Ok(Some(status)) => {
                if !status.success() {
                    return Err(format!("Claude Code exited immediately with status {status}"));
                }
                return Ok(if session_visible(dirs, provider, session_id) {
                    SpawnOutcome::Ready
                } else {
                    SpawnOutcome::Pending
                });
            }
            Ok(None) => {}
            Err(error) => return Err(format!("Could not inspect Claude Code process: {error}")),
        }
        if Instant::now() >= deadline {
            interrupt::track_mobile_new_session(provider, session_id, child);
            return Ok(SpawnOutcome::Pending);
        }
        thread::sleep(WAIT_POLL);
    }
}
