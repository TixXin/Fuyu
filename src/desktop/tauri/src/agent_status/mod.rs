#[cfg_attr(target_os = "macos", path = "approval_hotkeys_macos.rs")]
pub(crate) mod approval_hotkeys;
mod antigravity_desktop_send;
mod background;
pub(crate) mod config_dirs;
mod claude_desktop_send;
mod control;
pub(crate) mod git_state;
mod host;
pub(crate) mod mcp_config;
pub(crate) mod notices;
mod paste_submit;
pub(crate) mod per_agent_hooks;
pub(crate) mod quota;
pub(crate) mod reply_marker;
pub(crate) mod sound_packs;
mod terminal_send;
mod transcript;

use std::{
    fs,
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};

use serde_json::json;
use tauri::{AppHandle, Manager};

pub use fuyu_kernel::agent_status::{AgentHooksInstallResult, AgentHooksUninstallResult};
#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::{
    antigravity, claude_code, cleanup_for_app_uninstall, clear_external_owner, clear_external_status,
    codex_oauth_usage, codex_usage, cost, cursor, editor_extension, external, focus, harness, hooks_state, host_icon,
    may_auto_change_hooks, may_change_hook_files, merged_usage, notifications, parse_timestamp_ms, push_detail,
    read_agent_hooks_state, read_agent_hooks_state_in, read_agent_status_in, remote_hosts, remote_sessions,
    report_external_status, restore_hooks_after_reinstall, session_scan, sessions, snapshot, subagents, title,
    token_history, wezterm, PLUGIN_ID,
};
#[cfg(test)]
#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::{
    codex_threads, markers, session_files, third_party, tool_call, AGENT_STATUS_FILE_NAME,
};

use crate::system::windows_home_dir;
use hooks_state::AgentHooksState;
use snapshot::AgentStatusSnapshot;

pub(crate) use notices::{
    handle_reminder_action, opens_on_body_click, reminder_action_label, settings_changed,
    start_workers, stop_workers, wake_runner, workers_running,
};

#[tauri::command]
pub async fn get_agent_status(app: AppHandle) -> Result<AgentStatusSnapshot, String> {
    ensure_status_watch(&app);
    tauri::async_runtime::spawn_blocking(move || read_agent_status(app))
        .await
        .map_err(|error| format!("Failed to join the agent status task: {error}"))?
}

fn read_agent_status(app: AppHandle) -> Result<AgentStatusSnapshot, String> {
    read_agent_status_inner(app, true)
}

fn ensure_status_watch(app: &AppHandle) {
    let app = app.clone();
    fuyu_kernel::agent_status::status_watch::ensure_started(move || read_agent_status_inner(app.clone(), false));
}

fn read_agent_status_inner(app: AppHandle, ensure_dir: bool) -> Result<AgentStatusSnapshot, String> {
    let app_dir = crate::home_dir::agent_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    if ensure_dir && may_change_hook_files() {
        fs::create_dir_all(&app_dir)
            .map_err(|error| format!("Failed to create app data directory: {error}"))?;
    }

    Ok(read_agent_status_in(&app_dir))
}

#[tauri::command]
pub fn clear_agent_status(app: AppHandle, provider: String) -> Result<AgentStatusSnapshot, String> {
    let builtin = harness::with_status_light().any(|(id, _)| id == provider);
    if !builtin && !fuyu_kernel::agent_status::third_party::is_third_party_id(&provider) {
        return if external::clear_by_id(&provider) {
            host::notify_changed();
            read_agent_status(app)
        } else {
            Err("Unsupported agent provider.".to_string())
        };
    }
    crate::dev_lane::refuse_in_preview("clear the agents' status")?;
    let app_dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    fuyu_kernel::agent_status::clear_agent_status_in(&app_dir, &provider)
}

static HOOKS_REPAIRED: AtomicBool = AtomicBool::new(false);

pub(super) fn repair_hooks_once(repaired: &AtomicBool, allowed: bool, run: impl FnOnce()) -> bool {
    if !allowed || repaired.swap(true, Ordering::SeqCst) {
        return false;
    }
    run();
    true
}

fn run_hook_repairs() {
    if let Ok(home_dir) = windows_home_dir() {
        if let Some(app_dir) = crate::home_dir::current()
            .map(Path::to_path_buf)
            .or_else(crate::home_dir::real_home)
        {
            if let Err(error) = restore_hooks_after_reinstall(&app_dir, &home_dir) {
                eprintln!("failed to restore hooks after reinstall: {error}");
            }
            if let Err(error) = claude_code::upgrade_exec_form_hooks(&app_dir, &home_dir) {
                eprintln!("failed to rewrite the Claude Code hooks: {error}");
            }
        }
        if let Err(error) = cursor::remove_legacy_approval_hooks(&home_dir) {
            eprintln!("failed to remove legacy Cursor approval hooks: {error}");
        }
    }
    reply_marker::upgrade_installed();
}

pub(super) fn ensure_hooks_repaired() {
    repair_hooks_once(&HOOKS_REPAIRED, may_auto_change_hooks(), || {
        if let Err(error) = std::thread::Builder::new()
            .name("fuyu-agent-hooks-repair".into())
            .spawn(run_hook_repairs)
        {
            HOOKS_REPAIRED.store(false, Ordering::SeqCst);
            eprintln!("failed to start hook repair thread: {error}");
        }
    });
}

pub fn init() {
    background::register();
}

pub(crate) fn start_background(app: &AppHandle) {
    notices::init(app);
    host::listen_for_hidden_providers();
}

#[tauri::command]
pub async fn install_agent_status_hooks(app: AppHandle) -> Result<AgentHooksInstallResult, crate::user_error::UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let app_dir = crate::home_dir::agent_home(app.path())
            .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
        fuyu_kernel::agent_status::install_agent_status_hooks_in(&app_dir)
    })
    .await
    .map_err(|error| format!("Failed to join the agent hooks task: {error}"))?
    .map_err(fuyu_kernel::agent_status::hook_turn::user_error)
}

#[tauri::command]
pub async fn uninstall_agent_status_hooks(app: AppHandle) -> Result<AgentHooksUninstallResult, crate::user_error::UserError> {
    crate::dev_lane::refuse_in_preview("remove the agents' hooks")?;
    let app_dir = crate::home_dir::agent_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        fuyu_kernel::agent_status::uninstall::uninstall_agent_status_hooks_now(&app_dir)
    })
    .await
    .map_err(|error| format!("Failed to join the agent hooks task: {error}"))?
    .map_err(fuyu_kernel::agent_status::hook_turn::user_error)
}

pub(crate) fn reinstall_hooks_after_rename(app: &AppHandle) -> Result<bool, String> {
    if !may_auto_change_hooks() {
        return Ok(false);
    }
    let app_dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    fuyu_kernel::agent_status::reinstall_hooks_after_rename_in(&app_dir)
}

#[tauri::command]
pub async fn list_agent_sessions(
    app: AppHandle,
    window_hours: Option<u32>,
) -> Result<Vec<subagents::ListedSession>, String> {
    let window_ms = window_hours.map_or_else(host::session_window_ms, |hours| i64::from(hours.clamp(1, 24)) * 60 * 60 * 1000);
    let app_dir = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    let agent_dir = crate::home_dir::agent_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    tauri::async_runtime::spawn_blocking(move || {
        windows_home_dir().map(|home_dir| {
            let read = fuyu_kernel::agent_status::scan_hub::read(&home_dir, &app_dir, &agent_dir, window_ms, host::SHARED_MAX_AGE_MS);
            if read.fresh {
                host::observe_scan(&read.scanned.raw, &agent_dir, window_ms);
            }
            read.scanned.listed.clone()
        })
    })
    .await
    .map_err(|error| format!("Failed to join the agent sessions task: {error}"))?
}

#[tauri::command]
pub async fn get_agent_push_detail(
    app: AppHandle,
    provider: String,
    session_id: String,
    remote_host: Option<String>,
) -> Result<push_detail::PushDetail, crate::user_error::UserError> {
    if provider != "claudeCode" {
        return Ok(push_detail::PushDetail::default());
    }
    let home_dir = match remote_host {
        Some(host) => {
            let app_dir = remote_app_dir(&app)?;
            remote_sessions::mirrored_home(&app_dir, &host).ok_or_else(|| {
                crate::user_error::UserError::new("remoteHosts.unknown", format!("Unknown SSH computer {host}.")).arg("host", host)
            })?
        }
        None => windows_home_dir()?,
    };
    tauri::async_runtime::spawn_blocking(move || {
        push_detail::claude_transcript(&home_dir, &session_id)
            .and_then(|path| session_scan::read_tail(&path))
            .map(|tail| push_detail::claude_push_detail(&tail))
            .unwrap_or_default()
    })
    .await
    .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))
}

#[tauri::command]
pub async fn list_ssh_hosts() -> Result<Vec<String>, crate::user_error::UserError> {
    let home_dir = windows_home_dir()?;
    let config = std::fs::read_to_string(home_dir.join(".ssh").join("config")).unwrap_or_default();
    Ok(remote_hosts::ssh_config_hosts(&config))
}

#[tauri::command]
pub async fn get_agent_remote_hosts(app: AppHandle) -> Result<Vec<remote_sessions::RemoteHostStatus>, crate::user_error::UserError> {
    Ok(remote_sessions::statuses(&remote_app_dir(&app)?))
}

#[tauri::command]
pub async fn set_agent_remote_hosts(app: AppHandle, hosts: Vec<String>) -> Result<Vec<String>, crate::user_error::UserError> {
    let saved = remote_hosts::write(&remote_app_dir(&app)?, &hosts)?;
    remote_sessions::refresh_soon();
    Ok(saved)
}

#[tauri::command]
pub async fn get_agent_custom_hosts(app: AppHandle) -> Result<Vec<remote_hosts::CustomHost>, crate::user_error::UserError> {
    Ok(remote_hosts::custom(&remote_app_dir(&app)?))
}

#[tauri::command]
pub async fn add_agent_remote_host(app: AppHandle, host: remote_hosts::CustomHost) -> Result<Vec<remote_hosts::CustomHost>, crate::user_error::UserError> {
    let added = remote_hosts::add_custom(&remote_app_dir(&app)?, &host)?;
    remote_sessions::refresh_soon();
    Ok(added)
}

#[tauri::command]
pub async fn remove_agent_remote_host(app: AppHandle, name: String) -> Result<Vec<remote_hosts::CustomHost>, crate::user_error::UserError> {
    let remaining = remote_hosts::remove_custom(&remote_app_dir(&app)?, &name)?;
    remote_sessions::refresh_soon();
    Ok(remaining)
}

#[tauri::command]
pub async fn refresh_agent_remote_hosts() {
    remote_sessions::refresh_soon();
}

fn remote_app_dir(app: &AppHandle) -> Result<std::path::PathBuf, crate::user_error::UserError> {
    crate::home_dir::fuyu_home(app.path())
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))
}

#[tauri::command]
pub async fn focus_agent_window(
    app: AppHandle,
    provider: String,
    cwd: Option<String>,
    title: Option<String>,
    session_id: Option<String>,
) -> Result<bool, String> {
    let app_dir = crate::home_dir::agent_home(app.path()).ok();
    let provider_for_event = provider.clone();
    let session_for_event = session_id.clone().unwrap_or_default();
    let focused = tauri::async_runtime::spawn_blocking(move || {
        focus::focus_session(app_dir.as_deref(), &provider, cwd.as_deref(), title.as_deref(), session_id.as_deref())
    })
    .await
    .map_err(|error| format!("Failed to join the window focus task: {error}"))?;
    if let Some(editor) = focused.missing_extension {
        let name = editor_extension::editor_name(&editor).unwrap_or(&editor).to_string();
        let payload = json!({ "app": editor, "name": name });
        let _ = crate::island::entry::tell(&app, EDITOR_EXTENSION_MISSING_EVENT, payload);
    } else if focused.found && !focused.exact && !session_for_event.is_empty() {
        if let Some((focused_app, name)) = focused.focused_app {
            let payload = json!({
                "provider": provider_for_event,
                "sessionId": session_for_event,
                "app": focused_app,
                "name": name,
            });
            let _ = crate::island::entry::tell(&app, FOCUS_WINDOW_ONLY_EVENT, payload);
        }
    } else if let Some(missing) = focused.missing.filter(|_| !session_for_event.is_empty()) {
        let payload = json!({ "provider": provider_for_event, "sessionId": session_for_event, "reason": missing.reason() });
        let _ = crate::island::entry::tell(&app, FOCUS_NOT_FOUND_EVENT, payload);
    }
    Ok(focused.found)
}

const EDITOR_EXTENSION_MISSING_EVENT: &str = "agent-editor-extension-missing";
const FOCUS_WINDOW_ONLY_EVENT: &str = "agent-focus-window-only";
const FOCUS_NOT_FOUND_EVENT: &str = "agent-focus-not-found";

#[tauri::command]
pub async fn get_editor_extension_states() -> Vec<editor_extension::EditorExtensionState> {
    tauri::async_runtime::spawn_blocking(editor_extension::states).await.unwrap_or_default()
}

#[tauri::command]
pub async fn install_editor_extension(app: String) -> Result<(), crate::user_error::UserError> {
    tauri::async_runtime::spawn_blocking(move || editor_extension::install(&app))
        .await
        .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

#[tauri::command]
pub async fn agent_sessions_in_front(app: AppHandle, sessions: Vec<focus::SessionRef>) -> Result<Vec<String>, String> {
    let app_dir = crate::home_dir::agent_home(app.path()).ok();
    tauri::async_runtime::spawn_blocking(move || focus::sessions_in_front(app_dir.as_deref(), &sessions))
        .await
        .map_err(|error| format!("Failed to join the window check: {error}"))
}

#[tauri::command]
pub async fn get_agent_usage(app: AppHandle) -> Result<Option<merged_usage::AgentUsage>, String> {
    let home_dir = windows_home_dir()?;
    let app_dir = crate::home_dir::agent_home(app.path()).ok();
    merged_usage::claude_usage(&home_dir, app_dir.as_deref()).await
}

#[tauri::command]
pub async fn get_codex_usage(ask_openai: Option<bool>, refresh: Option<bool>) -> Result<Option<merged_usage::AgentUsage>, String> {
    let home_dir = windows_home_dir()?;
    Ok(codex_oauth_usage::read_merged(&home_dir, ask_openai.unwrap_or(false), refresh.unwrap_or(false))
        .await?
        .map(fuyu_kernel::agent_status::usage::AgentUsage::into_typed))
}

#[tauri::command]
pub async fn get_agent_cost(app: AppHandle) -> Result<Option<cost::AgentCost>, String> {
    let home_dir = windows_home_dir()?;
    let fuyu_home = crate::home_dir::fuyu_home(app.path()).ok();
    let now_ms = chrono::Utc::now().timestamp_millis();
    tauri::async_runtime::spawn_blocking(move || cost::read(&home_dir, fuyu_home.as_deref(), now_ms))
        .await
        .map_err(|error| format!("Failed to join the agent cost task: {error}"))
}

#[tauri::command]
pub async fn get_agent_token_history(app: AppHandle) -> Result<token_history::TokenHistoryResponse, String> {
    let home_dir = windows_home_dir()?;
    let fuyu_home = crate::home_dir::fuyu_home(app.path()).ok();
    let now_ms = chrono::Utc::now().timestamp_millis();
    tauri::async_runtime::spawn_blocking(move || token_history::read(&home_dir, fuyu_home.as_deref(), now_ms))
        .await
        .map_err(|error| format!("Failed to join the agent token history task: {error}"))
}

#[tauri::command]
pub async fn get_agent_host_icon(path: String) -> Result<Option<String>, String> {
    tauri::async_runtime::spawn_blocking(move || host_icon::icon_data_url(&path))
        .await
        .map_err(|error| format!("Failed to join the host icon task: {error}"))
}

#[tauri::command]
pub async fn get_agent_hooks_state(app: AppHandle) -> Result<AgentHooksState, String> {
    let app_dir = crate::home_dir::agent_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?;
    tauri::async_runtime::spawn_blocking(move || read_agent_hooks_state(&app_dir))
        .await
        .map_err(|error| format!("Failed to join the agent hooks task: {error}"))?
}

#[tauri::command]
pub fn list_agent_effort_labels() -> Result<std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>, String> {
    Ok(std::collections::BTreeMap::new())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::agent_status::get_agent_status,
            crate::agent_status::clear_agent_status,
            crate::agent_status::install_agent_status_hooks,
            crate::agent_status::uninstall_agent_status_hooks,
            crate::agent_status::per_agent_hooks::install_agent_hooks,
            crate::agent_status::per_agent_hooks::uninstall_agent_hooks,
            crate::agent_status::get_agent_hooks_state,
            crate::agent_status::focus_agent_window,
            crate::agent_status::get_editor_extension_states,
            crate::agent_status::install_editor_extension,
            crate::agent_status::agent_sessions_in_front,
            crate::agent_status::get_agent_host_icon,
            crate::agent_status::list_agent_sessions,
            crate::agent_status::list_agent_effort_labels,
            crate::agent_status::get_agent_push_detail,
            crate::agent_status::list_ssh_hosts,
            crate::agent_status::get_agent_remote_hosts,
            crate::agent_status::set_agent_remote_hosts,
            crate::agent_status::get_agent_custom_hosts,
            crate::agent_status::add_agent_remote_host,
            crate::agent_status::remove_agent_remote_host,
            crate::agent_status::refresh_agent_remote_hosts,
            crate::agent_status::get_agent_usage, crate::agent_status::get_codex_usage, crate::agent_status::get_agent_cost, crate::agent_status::get_agent_token_history,
            crate::agent_status::quota::get_agent_tide, crate::agent_status::quota::get_quota_reset_subs, crate::agent_status::quota::set_quota_reset_subs,
            crate::agent_status::notices::adopt_agent_seen_turns, crate::agent_status::notices::mark_agent_session_seen, crate::agent_status::notices::report_agent_hidden_sessions,
            crate::agent_status::git_state::get_agent_session_git_state,
            crate::agent_status::git_state::open_agent_session_pr,
            crate::agent_status::reply_marker::get_reply_marker_state,
            crate::agent_status::reply_marker::set_reply_marker,
            crate::agent_status::sound_packs::list_sound_packs, crate::agent_status::sound_packs::import_sound_pack,
            crate::agent_status::sound_packs::remove_sound_pack, crate::agent_status::sound_packs::read_sound_pack_file,
            crate::agent_status::sound_packs::open_sound_pack_folder,
            crate::agent_status::approval_hotkeys::set_agent_approval_hotkeys,
            crate::agent_status::mcp_config::get_mcp_setup, crate::agent_status::mcp_config::install_mcp_client, crate::agent_status::mcp_config::uninstall_mcp_client,
            crate::agent_status::config_dirs::get_agent_config_dirs, crate::agent_status::config_dirs::set_agent_config_dir, crate::agent_status::config_dirs::reset_agent_config_dirs,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
