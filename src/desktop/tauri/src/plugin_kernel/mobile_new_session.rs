use std::{
    collections::BTreeSet,
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock, PoisonError},
};

use fuyu_kernel::{
    agent_status::{
        auto_hooks::provider_label,
        control::{
            find_strict_cli_binary, running_mobile_new_session_count, stop_all_mobile_new_sessions,
        },
        host as agent_host,
        notices::toast,
    },
    plugin_kernel::mobile_new_session_grants::{
        authorize_grant_window, authorize_read_window, claude_dir_trusted, is_grant_escalation,
        validate_allowed_dir_path, MobileNewSessionStore, NewSessionGrant, NewSessionLogEntry,
        SetNewSessionGrantInput, GRANTS_CHANGED_EVENT, GRANTS_FILE_NAME, LOG_FILE_NAME,
        SUPPORTED_AGENTS,
    },
    locale::Locale,
    reminders::{Reminder, ReminderIcon},
};
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

use super::system_control_grants::unix_millis;
use crate::system::windows_home_dir;

const HOST_CHANGED_EVENT: &str = "mobileNewSession.changed";
const RECENT_WINDOW_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const MAX_RECENT_DIRS: usize = 30;
const MAX_UI_LOGS: usize = 20;

static APP: OnceLock<AppHandle> = OnceLock::new();
static STORE: OnceLock<Mutex<MobileNewSessionStore>> = OnceLock::new();

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PairedPhoneSummary {
    pub id: String,
    pub name: String,
    pub paired_at: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentDirCandidate {
    pub path: String,
    pub label: String,
    pub claude_trusted: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub forbidden_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledAgentOption {
    pub provider: String,
    pub installed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MobileNewSessionState {
    pub grant: NewSessionGrant,
    pub logs: Vec<NewSessionLogEntry>,
    pub paired_devices: Vec<PairedPhoneSummary>,
    pub recent_dirs: Vec<RecentDirCandidate>,
    pub installed_agents: Vec<InstalledAgentOption>,
    pub running_count: usize,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBridgeBook {
    #[serde(default)]
    devices: Vec<StoredBridgeDevice>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredBridgeDevice {
    id: String,
    name: String,
    #[serde(default)]
    paired_name: Option<String>,
    #[serde(default)]
    paired_at: i64,
}

fn data_paths(app: Option<&AppHandle>) -> (PathBuf, PathBuf) {
    let base = app
        .and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
        .unwrap_or_else(std::env::temp_dir);
    (base.join(GRANTS_FILE_NAME), base.join(LOG_FILE_NAME))
}

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let (grants_path, logs_path) = data_paths(Some(app));
    let _ = STORE.set(Mutex::new(MobileNewSessionStore::load(grants_path, logs_path)));
}

pub(crate) fn store() -> &'static Mutex<MobileNewSessionStore> {
    STORE.get_or_init(|| {
        let (grants_path, logs_path) = data_paths(APP.get());
        Mutex::new(MobileNewSessionStore::load(grants_path, logs_path))
    })
}

pub(crate) fn broadcast_grant(grant: &NewSessionGrant) {
    if let Some(app) = APP.get() {
        let _ = app.emit(GRANTS_CHANGED_EVENT, grant);
    }
    super::emit_to_host(HOST_CHANGED_EVENT, serde_json::json!({ "enabled": grant.enabled }));
}

pub(crate) fn notify_session_started(paired_name: &str, dir_label: &str, provider: &str, session_id: &str) {
    let agent = provider_label(provider);
    let locale = crate::kernel::locale();
    let title = match locale {
        Locale::Chinese => format!("手机「{paired_name}」在 {dir_label} 里新建了 {agent} 会话"),
        Locale::English => format!("Phone \"{paired_name}\" started a {agent} session in {dir_label}"),
    };
    let reminder = Reminder {
        id: toast::reminder_id(&format!("{provider}:{session_id}")),
        source: toast::SOURCE.to_owned(),
        icon: ReminderIcon::Bell,
        title,
        detail: Some(dir_label.to_owned()),
        snoozable: false,
        completable: true,
        owner_snoozes: false,
    };
    crate::kernel::outlet::push(reminder);
}

fn read_paired_devices(app_dir: &Path) -> Vec<PairedPhoneSummary> {
    let book_path = app_dir
        .join("plugins-v3")
        .join("data")
        .join("@fuyu")
        .join("mobile-bridge")
        .join("devices.json");
    let Ok(raw) = fs::read_to_string(&book_path) else {
        return Vec::new();
    };
    let Ok(book) = serde_json::from_str::<StoredBridgeBook>(&raw) else {
        return Vec::new();
    };
    book.devices
        .into_iter()
        .filter(|device| !device.id.trim().is_empty())
        .map(|device| {
            let label = device
                .paired_name
                .as_deref()
                .map(str::trim)
                .filter(|v| !v.is_empty())
                .unwrap_or(device.name.trim());
            PairedPhoneSummary {
                id: device.id,
                name: if label.is_empty() { "Phone".to_owned() } else { label.to_owned() },
                paired_at: device.paired_at,
            }
        })
        .collect()
}

fn read_recent_dirs(home_dir: &Path, app_dir: &Path, agent_dir: &Path) -> Vec<RecentDirCandidate> {
    let sessions = agent_host::local_and_remote(home_dir, app_dir, agent_dir, RECENT_WINDOW_MS);
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for session in sessions {
        if session.remote_host.is_some() {
            continue;
        }
        let Some(raw) = session.cwd.as_deref().map(str::trim).filter(|v| !v.is_empty()) else {
            continue;
        };
        let key = if cfg!(windows) {
            raw.replace('\\', "/").to_ascii_lowercase()
        } else {
            raw.to_owned()
        };
        if !seen.insert(key) {
            continue;
        }
        let label = Path::new(raw)
            .file_name()
            .and_then(|name| name.to_str())
            .filter(|name| !name.is_empty())
            .unwrap_or(raw)
            .to_owned();
        match validate_allowed_dir_path(raw, home_dir, app_dir) {
            Ok(canonical) => {
                let trusted = claude_dir_trusted(home_dir, &canonical);
                out.push(RecentDirCandidate {
                    path: canonical.to_string_lossy().to_string(),
                    label,
                    claude_trusted: trusted,
                    forbidden_reason: None,
                });
            }
            Err(error) => {
                out.push(RecentDirCandidate {
                    path: raw.to_owned(),
                    label,
                    claude_trusted: false,
                    forbidden_reason: Some(error.message().to_owned()),
                });
            }
        }
        if out.len() >= MAX_RECENT_DIRS {
            break;
        }
    }
    out
}

fn read_installed_agents(home_dir: &Path) -> Vec<InstalledAgentOption> {
    SUPPORTED_AGENTS
        .iter()
        .map(|provider| {
            let installed = match *provider {
                "claudeCode" => find_strict_cli_binary(home_dir, "claude").is_some(),
                _ => false,
            };
            InstalledAgentOption {
                provider: (*provider).to_owned(),
                installed,
            }
        })
        .collect()
}

#[tauri::command]
pub async fn get_mobile_new_session_grant(app: AppHandle, window: WebviewWindow) -> Result<MobileNewSessionState, String> {
    authorize_read_window(window.label())?;
    let app_dir = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let agent_dir = crate::home_dir::agent_home(app.path()).map_err(|error| error.to_string())?;
    let home_dir = windows_home_dir()?;
    tauri::async_runtime::spawn_blocking(move || {
        let (grant, logs) = {
            let guard = store().lock().unwrap_or_else(PoisonError::into_inner);
            (guard.grant().clone(), guard.logs().into_iter().take(MAX_UI_LOGS).collect())
        };
        let paired_devices = read_paired_devices(&app_dir);
        let recent_dirs = read_recent_dirs(&home_dir, &app_dir, &agent_dir);
        let installed_agents = read_installed_agents(&home_dir);
        let running_count = running_mobile_new_session_count();
        MobileNewSessionState {
            grant,
            logs,
            paired_devices,
            recent_dirs,
            installed_agents,
            running_count,
        }
    })
    .await
    .map_err(|error| format!("Failed to read mobile new-session grants: {error}"))
}

#[tauri::command]
pub async fn set_mobile_new_session_grant(
    app: AppHandle,
    window: WebviewWindow,
    input: SetNewSessionGrantInput,
    stop_running: Option<bool>,
) -> Result<NewSessionGrant, String> {
    let label = window.label().to_owned();
    let current = store().lock().unwrap_or_else(PoisonError::into_inner).grant().clone();
    let escalating = is_grant_escalation(&current, &input);
    authorize_grant_window(&label, escalating)?;
    let app_dir = crate::home_dir::fuyu_home(app.path()).map_err(|error| error.to_string())?;
    let home_dir = windows_home_dir()?;
    let updated = tauri::async_runtime::spawn_blocking(move || {
        let mut guard = store().lock().unwrap_or_else(PoisonError::into_inner);
        let next = guard.apply_update(input, &home_dir, &app_dir, unix_millis())?;
        drop(guard);
        if !next.enabled && stop_running == Some(true) {
            let _ = stop_all_mobile_new_sessions();
        }
        Ok::<NewSessionGrant, String>(next)
    })
    .await
    .map_err(|error| format!("Failed to save mobile new-session grants: {error}"))??;
    broadcast_grant(&updated);
    Ok(updated)
}

#[tauri::command]
pub fn clear_mobile_new_session_log(window: WebviewWindow) -> Result<(), String> {
    authorize_grant_window(window.label(), false)?;
    store().lock().unwrap_or_else(PoisonError::into_inner).clear_logs()
}

#[tauri::command]
pub fn stop_mobile_new_sessions(window: WebviewWindow) -> Result<usize, String> {
    authorize_grant_window(window.label(), false)?;
    Ok(stop_all_mobile_new_sessions())
}
