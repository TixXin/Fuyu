use std::path::Path;

use plugin_base::{host_service, ServeError};

#[allow(unused_imports)]
pub(crate) use fuyu_kernel::agent_status::host::{
    AgentFocus, AgentRemoteHosts, AgentSessions, AgentUsages, AgentWatch,
};
pub(super) use fuyu_kernel::agent_status::host::{notify_changed, session_window_ms, SHARED_MAX_AGE_MS};
use fuyu_kernel::agent_status::{
    codex_oauth_usage,
    host::{
        dirs as kernel_dirs, is_watching, label, on_host_disconnected, read_extra_usages,
        mark_hidden, read_usage_prefs, report_usage, sessions_for_host_shared,
        set_watching_with_activity, switched_on as kernel_switched_on, HostServiceError,
    },
};

use super::{focus, merged_usage, remote_sessions, sessions::AgentSessionSummary};
use crate::system::windows_home_dir;

pub(super) fn to_serve_error(error: HostServiceError) -> ServeError {
    match error.method {
        Some(method) => ServeError::bad_params(method, error.message),
        None => ServeError::new(error.code, error.message),
    }
}

pub(super) fn switched_on() -> Result<(), ServeError> {
    kernel_switched_on().map_err(to_serve_error)
}

pub(super) fn dirs() -> Result<(std::path::PathBuf, std::path::PathBuf), ServeError> {
    kernel_dirs().map_err(to_serve_error)
}

pub(super) fn observe_scan(raw_sessions: &[AgentSessionSummary], agent_dir: &Path, window_ms: i64) {
    let busy = raw_sessions.iter().any(|session| matches!(session.phase, "running" | "waiting"))
        || fuyu_kernel::agent_approval::has_pending();
    crate::system::keep_awake::sync_agent_busy(busy);
    fuyu_kernel::agent_status::host::observe_scan(raw_sessions, agent_dir, window_ms);
}

fn hidden_providers() -> Vec<String> {
    match crate::todos::try_kernel() {
        Some(kernel) => kernel.foundation().background_settings().agent_hidden_providers,
        None => crate::kernel::settings().read::<fuyu_kernel::background::BackgroundSettings>().agent_hidden_providers,
    }
}

pub(super) fn listen_for_hidden_providers() {
    static LISTENING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if LISTENING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return;
    }
    use crate::kernel::settings::Stored;
    crate::kernel::on_settings(|_, change| {
        if change.keys.contains(fuyu_kernel::background::BackgroundSettings::KEY) {
            notify_changed();
        }
    });
}

#[host_service("agents.sessions")]
fn sessions_for_host() -> Result<AgentSessions, ServeError> {
    switched_on()?;
    let (app_dir, agent_dir) = dirs()?;
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let snapshot = mark_hidden(sessions_for_host_shared(&home_dir, &app_dir, &agent_dir, session_window_ms()), &hidden_providers());
    let busy = snapshot.sessions.iter().any(|session| matches!(session.phase.as_str(), "running" | "waiting"))
        || snapshot.others.iter().any(|other| matches!(other.phase.as_str(), "running" | "waiting"))
        || fuyu_kernel::agent_approval::has_pending();
    crate::system::keep_awake::sync_agent_busy(busy);
    Ok(snapshot)
}

#[host_service("agents.watch")]
fn watch_for_host(call: &plugin_base::Call, watching: bool, seq: Option<u64>, activity: Option<bool>) -> Result<AgentWatch, ServeError> {
    let connection_id = call.connection_id();
    if watching && !call.peer_gone() {
        switched_on()?;
    }
    let wanted = watching && !call.peer_gone();
    let wants_activity = wanted && activity.unwrap_or(false);
    let needs_hook = set_watching_with_activity(wanted, wants_activity, Some(connection_id), seq).map_err(|error| ServeError::new("failed", error))?;
    if needs_hook {
        call.on_peer_gone(move || on_host_disconnected(connection_id));
    }
    Ok(AgentWatch { watching: is_watching() })
}

#[host_service("agents.usage", timeout_ms = 60000)]
async fn usage_for_host(refresh: Option<bool>) -> Result<AgentUsages, ServeError> {
    switched_on()?;
    let force = refresh.unwrap_or(false);
    let home_dir = windows_home_dir().map_err(|error| ServeError::new("failed", error))?;
    let agent_dir = dirs().ok().map(|(_, agent_dir)| agent_dir);
    let (prefs, ask_codex_openai) = read_usage_prefs();
    if force {
        let _ = fuyu_kernel::claude_usage::refresh_claude_usage().await;
    }
    let claude_home = home_dir.clone();
    let claude_dir = agent_dir.clone();
    let claude_task = tauri::async_runtime::spawn(async move { merged_usage::claude_usage(&claude_home, claude_dir.as_deref()).await });
    let codex_task = tauri::async_runtime::spawn(async move { codex_oauth_usage::read_merged(&home_dir, ask_codex_openai, force).await });
    let extra_task = tauri::async_runtime::spawn(read_extra_usages(force));
    let claude = claude_task
        .await
        .map_err(|error| ServeError::new("failed", error.to_string()))?
        .map_err(|error| ServeError::new("failed", error))?
        .map(|usage| report_usage(usage, |error| label(&error.kind)));
    let codex = codex_task
        .await
        .ok()
        .and_then(Result::ok)
        .flatten()
        .map(|usage| report_usage(usage, |()| String::new()));
    let extra = extra_task.await.ok().flatten();
    Ok(AgentUsages { claude, codex, extra, prefs: Some(prefs) })
}

#[host_service("agents.focus")]
fn focus_for_host(provider: String, session_id: Option<String>, cwd: Option<String>, title: Option<String>) -> Result<AgentFocus, ServeError> {
    if provider.is_empty() {
        return Err(ServeError::bad_params("agents.focus", "provider names the agent, for example claudeCode"));
    }
    switched_on()?;
    let (_, agent_dir) = dirs()?;
    let focused = focus::focus_session(Some(&agent_dir), &provider, cwd.as_deref(), title.as_deref(), session_id.as_deref());
    Ok(AgentFocus { found: focused.found })
}

#[host_service("agents.remoteHosts")]
fn remote_hosts_for_host() -> Result<AgentRemoteHosts, ServeError> {
    switched_on()?;
    let (app_dir, _) = dirs()?;
    Ok(AgentRemoteHosts { hosts: remote_sessions::statuses(&app_dir) })
}

#[cfg(test)]
static WATCH_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
pub(super) fn watch_test_lock() -> std::sync::MutexGuard<'static, ()> {
    WATCH_TEST_LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[cfg(test)]
fn set_watching(watching: bool) -> Result<(), String> {
    set_watching_with_activity(watching, false, None, None).map(|_| ())
}

#[cfg(test)]
pub(super) fn set_watching_for_test(watching: bool) {
    assert!(set_watching(watching).is_ok());
}

#[cfg(test)]
pub(super) fn is_watching_for_test() -> bool {
    is_watching()
}

#[cfg(test)]
#[path = "host_tests.rs"]
mod tests;
