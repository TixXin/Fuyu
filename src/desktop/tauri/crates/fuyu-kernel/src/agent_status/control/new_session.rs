use std::{
    path::{Path, PathBuf},
    sync::{Mutex, PoisonError},
};

use serde::Serialize;

use crate::plugin_kernel::mobile_new_session_grants::{
    clean_device_id, clip_display_name, display_path_for_phone, generate_uuid_v4,
    read_paired_device_book, text_sha256_prefix, verify_allowed_dir_for_launch,
    MobileNewSessionStore, NewSessionLogEntry, PairedDeviceRecord, PhoneNewSessionLogEntry,
    BUSY_RETRY_AFTER_MS, MAX_RUNNING, MIN_INTERVAL_MS, PER_DAY, PER_TEN_MINUTES, SUPPORTED_AGENTS,
};

use super::{
    interrupt,
    l1::{sanitize_prompt_text, ControlDirs},
    new_session_spawn::{spawn_and_wait_claude, CLAUDE_EFFORTS},
    validate_terminal_text, MAX_PROMPT_BYTES,
};

pub use super::new_session_spawn::{
    build_claude_new_session_args, find_strict_cli_binary, find_strict_cli_binary_in_paths,
    is_valid_client_id, is_valid_uuid, SpawnOutcome,
};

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
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(feature = "ts-rs", ts(optional))]
    pub paired_name: Option<String>,
}

pub struct PreparedSessionLaunch {
    pub token: u64,
    pub now_ms: i64,
    pub device_id: String,
    pub paired_name: String,
    pub dir_id: String,
    pub dir_label: String,
    pub canonical_dir: PathBuf,
    pub provider: String,
    pub permission_mode: String,
    pub session_id: String,
    pub cli: PathBuf,
    pub args: Vec<String>,
    pub stdin_text: String,
    pub text_bytes: usize,
    pub text_hash: String,
    pub client_id: String,
}

pub enum PrepareStartOutcome {
    Immediate(StartSessionResult),
    Ready(PreparedSessionLaunch),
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
            paired_name: None,
        }
    }

    fn accepted(
        provider: String,
        session_id: String,
        pending: bool,
        dir_label: Option<String>,
        paired_name: Option<String>,
    ) -> Self {
        Self {
            accepted: true,
            provider: Some(provider),
            session_id: Some(session_id),
            pending: pending.then_some(true),
            error_code: None,
            message: None,
            retry_after_ms: None,
            dir_label,
            paired_name,
        }
    }
}

pub fn new_session_options_in(
    store: &MobileNewSessionStore,
    home_dir: &Path,
    app_dir: &Path,
    device_id: &str,
) -> NewSessionOptionsResult {
    let paired_book = read_paired_device_book(app_dir).ok();
    new_session_options_with(
        store,
        home_dir,
        app_dir,
        paired_book.as_deref(),
        device_id,
        find_strict_cli_binary,
    )
}

pub fn new_session_options_with(
    store: &MobileNewSessionStore,
    home_dir: &Path,
    app_dir: &Path,
    paired_book: Option<&[PairedDeviceRecord]>,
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
    if !grant.enabled || store.is_device_authorized(device_id, paired_book).is_none() {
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

pub fn new_session_log_for_phone(
    store: &MobileNewSessionStore,
    home_dir: &Path,
    app_dir: &Path,
    device_id: &str,
    limit: usize,
) -> Vec<PhoneNewSessionLogEntry> {
    let paired_book = read_paired_device_book(app_dir).ok();
    store.phone_logs_for_device(device_id, home_dir, paired_book.as_deref(), limit)
}

pub fn prepare_start_session(
    store: &mut MobileNewSessionStore,
    dirs: ControlDirs<'_>,
    paired_book: Option<&[PairedDeviceRecord]>,
    req: StartSessionRequest,
    running_count: usize,
    now_ms: i64,
    find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
) -> PrepareStartOutcome {
    let Some(device_id) = clean_device_id(&req.device_id) else {
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "BAD_PARAMS",
            "deviceId is required",
            None,
        ));
    };
    let client_id = req.client_id.trim().to_owned();
    if !is_valid_client_id(&client_id) {
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "BAD_PARAMS",
            "clientId must be a non-empty string up to 64 characters",
            None,
        ));
    }
    if let Err(hit) = store.check_denied_rate_limit(&device_id, now_ms) {
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            hit.code,
            "Too many rejected new-session requests recently. Try again shortly.",
            Some(hit.retry_after_ms),
        ));
    }
    let fallback_paired_name = clip_display_name(&req.paired_name);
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

    let record_failure = |store: &mut MobileNewSessionStore,
                          paired_name: &str,
                          dir_label: String,
                          dir_path: String,
                          code: &str,
                          retry_after_ms: Option<i64>,
                          unauthorized: bool| {
        store.record_denied(
            NewSessionLogEntry {
                at: now_ms,
                device_id: device_id.clone(),
                paired_name: paired_name.to_owned(),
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
            unauthorized,
            false,
            false,
        );
    };

    if !store.grant().enabled {
        record_failure(
            store,
            &fallback_paired_name,
            String::new(),
            String::new(),
            "NEW_SESSION_NOT_ALLOWED",
            None,
            true,
        );
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "NEW_SESSION_NOT_ALLOWED",
            "Starting new AI sessions from a phone is turned off on this computer.",
            None,
        ));
    }
    let Some(paired_record) = store.is_device_authorized(&device_id, paired_book) else {
        record_failure(
            store,
            &fallback_paired_name,
            String::new(),
            String::new(),
            "DEVICE_NOT_ALLOWED",
            None,
            true,
        );
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "DEVICE_NOT_ALLOWED",
            "This phone is not allowed to start new AI sessions on this computer.",
            None,
        ));
    };
    let paired_name = clip_display_name(&paired_record.display_name);

    if let Some(previous) = store.find_idempotent(&device_id, &client_id, now_ms) {
        return PrepareStartOutcome::Immediate(StartSessionResult::accepted(
            previous.provider.clone(),
            previous.session_id.clone(),
            previous.pending,
            Some(previous.dir_label.clone()),
            Some(paired_name),
        ));
    }
    if store.has_in_flight_client(&device_id, &client_id) {
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "RATE_LIMITED",
            "A matching new-session request is already starting.",
            Some(BUSY_RETRY_AFTER_MS),
        ));
    }
    if text_bytes > MAX_PROMPT_BYTES || validate_terminal_text(&req.text).is_err() {
        record_failure(store, &paired_name, String::new(), String::new(), "BAD_TEXT", None, false);
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "BAD_TEXT",
            "The first message must be non-empty, within 32 KB, and free of control characters.",
            None,
        ));
    }
    let Some(stored_dir) = store.find_dir(&dir_id).cloned() else {
        record_failure(
            store,
            &paired_name,
            String::new(),
            String::new(),
            "DIR_NOT_ALLOWED",
            None,
            false,
        );
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "DIR_NOT_ALLOWED",
            "This folder is not in the allowed list on the computer.",
            None,
        ));
    };
    let canonical_dir = match verify_allowed_dir_for_launch(&stored_dir, dirs.home, dirs.app) {
        Ok(path) => path,
        Err(code) => {
            record_failure(
                store,
                &paired_name,
                stored_dir.label.clone(),
                stored_dir.path.clone(),
                code,
                None,
                false,
            );
            let message = match code {
                "DIR_GONE" => "This folder no longer exists on the computer.",
                "DIR_NOT_TRUSTED" => "Open this folder once in Claude Code on the computer and accept the workspace trust prompt.",
                _ => "This folder changed or points somewhere else and was rejected for safety.",
            };
            return PrepareStartOutcome::Immediate(StartSessionResult::rejected(code, message, None));
        }
    };
    if !SUPPORTED_AGENTS.contains(&provider.as_str()) || !store.grant().agents.iter().any(|item| item == &provider) {
        record_failure(
            store,
            &paired_name,
            stored_dir.label.clone(),
            stored_dir.path.clone(),
            "AGENT_NOT_ALLOWED",
            None,
            false,
        );
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "AGENT_NOT_ALLOWED",
            "This agent is not allowed to start from a phone on this computer.",
            None,
        ));
    }
    let Some(cli) = find_cli(dirs.home, "claude") else {
        record_failure(
            store,
            &paired_name,
            stored_dir.label.clone(),
            stored_dir.path.clone(),
            "AGENT_NOT_INSTALLED",
            None,
            false,
        );
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            "AGENT_NOT_INSTALLED",
            "Claude Code could not be found on this computer.",
            None,
        ));
    };
    let cap = store.grant().max_permission_mode;
    let session_id = match generate_uuid_v4() {
        Ok(id) => id,
        Err(error) => {
            record_failure(
                store,
                &paired_name,
                stored_dir.label.clone(),
                stored_dir.path.clone(),
                "SPAWN_FAILED",
                None,
                false,
            );
            return PrepareStartOutcome::Immediate(StartSessionResult::rejected("SPAWN_FAILED", &error, None));
        }
    };
    let args = match build_claude_new_session_args(&session_id, &permission_mode, req.effort.as_deref(), cap) {
        Ok(args) => args,
        Err(code) => {
            record_failure(
                store,
                &paired_name,
                stored_dir.label.clone(),
                stored_dir.path.clone(),
                code,
                None,
                false,
            );
            let message = if code == "PERMISSION_MODE_NOT_ALLOWED" {
                "The requested permission mode exceeds the computer's limit."
            } else {
                "Invalid effort option."
            };
            return PrepareStartOutcome::Immediate(StartSessionResult::rejected(code, message, None));
        }
    };
    if let Err(hit) = store.check_rate_limit(&device_id, running_count, now_ms) {
        record_failure(
            store,
            &paired_name,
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
        return PrepareStartOutcome::Immediate(StartSessionResult::rejected(
            hit.code,
            message,
            Some(hit.retry_after_ms),
        ));
    }

    let token = store.reserve_launch(&device_id, &client_id, now_ms);
    let stdin_text = sanitize_prompt_text(&req.text);
    PrepareStartOutcome::Ready(PreparedSessionLaunch {
        token,
        now_ms,
        device_id,
        paired_name,
        dir_id,
        dir_label: stored_dir.label,
        canonical_dir,
        provider,
        permission_mode,
        session_id,
        cli,
        args,
        stdin_text,
        text_bytes,
        text_hash,
        client_id,
    })
}

pub fn finish_start_session(
    store: &mut MobileNewSessionStore,
    prepared: PreparedSessionLaunch,
    spawn_result: Result<SpawnOutcome, String>,
) -> (StartSessionResult, bool) {
    store.release_in_flight(prepared.token);
    let canonical_str = prepared.canonical_dir.to_string_lossy().to_string();
    let revoked_mid_flight = !store.grant().enabled || !store.has_device_grant(&prepared.device_id);
    match spawn_result {
        Ok(outcome) => {
            if revoked_mid_flight {
                store.record_denied(
                    NewSessionLogEntry {
                        at: prepared.now_ms,
                        device_id: prepared.device_id,
                        paired_name: prepared.paired_name,
                        dir_id: prepared.dir_id,
                        dir_label: prepared.dir_label,
                        dir_path: canonical_str,
                        provider: prepared.provider,
                        permission_mode: prepared.permission_mode,
                        session_id: Some(prepared.session_id),
                        accepted: false,
                        pending: false,
                        error_code: Some("DEVICE_NOT_ALLOWED".to_owned()),
                        retry_after_ms: None,
                        text_bytes: prepared.text_bytes,
                        text_sha256_prefix: prepared.text_hash,
                        client_id: prepared.client_id,
                    },
                    true,
                    true,
                    true,
                );
                return (
                    StartSessionResult::rejected(
                        "DEVICE_NOT_ALLOWED",
                        "Authorization was revoked while starting the session.",
                        None,
                    ),
                    true,
                );
            }
            let pending = outcome == SpawnOutcome::Pending;
            store.record_accepted(
                NewSessionLogEntry {
                    at: prepared.now_ms,
                    device_id: prepared.device_id,
                    paired_name: prepared.paired_name.clone(),
                    dir_id: prepared.dir_id,
                    dir_label: prepared.dir_label.clone(),
                    dir_path: canonical_str,
                    provider: prepared.provider.clone(),
                    permission_mode: prepared.permission_mode,
                    session_id: Some(prepared.session_id.clone()),
                    accepted: true,
                    pending,
                    error_code: None,
                    retry_after_ms: None,
                    text_bytes: prepared.text_bytes,
                    text_sha256_prefix: prepared.text_hash,
                    client_id: prepared.client_id,
                },
                true,
            );
            (
                StartSessionResult::accepted(
                    prepared.provider,
                    prepared.session_id,
                    pending,
                    Some(prepared.dir_label),
                    Some(prepared.paired_name),
                ),
                false,
            )
        }
        Err(reason) => {
            store.record_denied(
                NewSessionLogEntry {
                    at: prepared.now_ms,
                    device_id: prepared.device_id,
                    paired_name: prepared.paired_name,
                    dir_id: prepared.dir_id,
                    dir_label: prepared.dir_label,
                    dir_path: canonical_str,
                    provider: prepared.provider,
                    permission_mode: prepared.permission_mode,
                    session_id: None,
                    accepted: false,
                    pending: false,
                    error_code: Some("SPAWN_FAILED".to_owned()),
                    retry_after_ms: None,
                    text_bytes: prepared.text_bytes,
                    text_sha256_prefix: prepared.text_hash,
                    client_id: prepared.client_id,
                },
                false,
                true,
                true,
            );
            (StartSessionResult::rejected("SPAWN_FAILED", &reason, None), false)
        }
    }
}

struct InFlightGuard<'a> {
    store: &'a Mutex<MobileNewSessionStore>,
    token: Option<u64>,
}

impl Drop for InFlightGuard<'_> {
    fn drop(&mut self) {
        if let Some(token) = self.token.take() {
            let mut guard = self.store.lock().unwrap_or_else(PoisonError::into_inner);
            guard.release_in_flight(token);
        }
    }
}

pub fn start_session_in(
    store: &Mutex<MobileNewSessionStore>,
    dirs: ControlDirs<'_>,
    req: StartSessionRequest,
    now_ms: i64,
) -> StartSessionResult {
    let paired_book = read_paired_device_book(dirs.app).ok();
    start_session_locked(
        store,
        dirs,
        paired_book.as_deref(),
        req,
        interrupt::running_mobile_new_session_count,
        now_ms,
        find_strict_cli_binary,
        |cli, cwd, args, provider, session_id, device_id, stdin_text| {
            spawn_and_wait_claude(dirs, cli, cwd, args, provider, session_id, device_id, stdin_text)
        },
        |provider, session_id| {
            let _ = interrupt::stop_tracked_mobile_new_session(provider, session_id);
        },
    )
}

#[expect(clippy::too_many_arguments, reason = "testable lock-free launch harness takes explicit clock and hooks")]
pub fn start_session_locked(
    store: &Mutex<MobileNewSessionStore>,
    dirs: ControlDirs<'_>,
    paired_book: Option<&[PairedDeviceRecord]>,
    req: StartSessionRequest,
    running_count: impl FnOnce() -> usize,
    now_ms: i64,
    find_cli: impl Fn(&Path, &str) -> Option<PathBuf>,
    mut spawn_and_wait: impl FnMut(&Path, &Path, &[String], &str, &str, &str, String) -> Result<SpawnOutcome, String>,
    mut on_revoked_mid_flight: impl FnMut(&str, &str),
) -> StartSessionResult {
    let prepared = {
        let mut guard = store.lock().unwrap_or_else(PoisonError::into_inner);
        let running = running_count();
        match prepare_start_session(&mut guard, dirs, paired_book, req, running, now_ms, find_cli) {
            PrepareStartOutcome::Immediate(result) => return result,
            PrepareStartOutcome::Ready(prepared) => prepared,
        }
    };
    let mut release_guard = InFlightGuard {
        store,
        token: Some(prepared.token),
    };
    let provider = prepared.provider.clone();
    let session_id = prepared.session_id.clone();
    let spawn_result = spawn_and_wait(
        &prepared.cli,
        &prepared.canonical_dir,
        &prepared.args,
        &prepared.provider,
        &prepared.session_id,
        &prepared.device_id,
        prepared.stdin_text.clone(),
    );
    release_guard.token = None;
    let (result, revoked_mid_flight) = {
        let mut guard = store.lock().unwrap_or_else(PoisonError::into_inner);
        finish_start_session(&mut guard, prepared, spawn_result)
    };
    if revoked_mid_flight {
        on_revoked_mid_flight(&provider, &session_id);
    }
    result
}
