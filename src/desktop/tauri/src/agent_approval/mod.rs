mod audience;
pub(crate) mod background;
pub(crate) mod host;
mod submit;

use std::sync::Arc;
use tauri::{AppHandle, Emitter, Manager, WebviewWindow};

pub(crate) use fuyu_kernel::agent_approval::{
    activity_hook_url, can_approve_provider, compat, config, decide_user, endpoint, grants, has_pending,
    hook_endpoint_unknown, hook_token, hook_url, init_service, list_plugin_audit, list_plugin_grants, opencode,
    opencode_service_state, pending_requests, question_hook_url, remote_hook_token, serving, set_enabled,
    set_plugin_grant, start_serving, stop_serving, Agent, Answers, ApprovalGrantLevel, ApprovalNotification,
    ApprovalRequest, Decision, OpencodeService, PluginApprovalAuditEntry, PluginApprovalGrant, ServiceEnv,
    CLOSED_EVENT, REQUESTED_EVENT,
};
pub use fuyu_kernel::agent_approval::shutdown;

use crate::plugin_kernel::worker::Worker;

pub fn init(app: &AppHandle) -> Result<(), String> {
    compat::set_status_bridge(
        crate::agent_status::claimed_elsewhere,
        crate::agent_status::codex_reviews_its_own_approvals,
    );
    let config_path = crate::home_dir::fuyu_home(app.path())
        .map_err(|error| format!("Failed to resolve app data directory: {error}"))?
        .join(config::CONFIG_FILE_NAME);
    let emitter = app.clone();
    let on_notification: Arc<dyn Fn(ApprovalNotification) + Send + Sync> = Arc::new(move |event| {
        crate::webview_memory::wake(&emitter, crate::island::WINDOW_LABEL);
        let _ = match event {
            ApprovalNotification::Requested(request) => emitter.emit(REQUESTED_EVENT, request),
            ApprovalNotification::Closed(payload) => emitter.emit(CLOSED_EVENT, payload),
        };
        crate::agent_status::wake_runner();
    });
    let grants_emitter = app.clone();
    let emit_grants: Arc<dyn Fn(Vec<PluginApprovalGrant>) + Send + Sync> = Arc::new(move |all| {
        let _ = grants_emitter.emit(grants::GRANTS_CHANGED_EVENT, all);
    });
    let emit_plugin_host = Arc::new(|name: &'static str, payload: serde_json::Value| {
        crate::plugin_kernel::emit_to_host(name, payload);
    });
    init_service(ServiceEnv {
        config_path,
        resolve_port: Box::new(crate::dev_lane::port),
        switched_on,
        dev_lane: crate::dev_lane::lane,
        real_home: crate::home_dir::real_home,
        yielding: crate::coexist::yielding,
        audience: Arc::new(audience::Desk),
        on_notification,
        emit_grants,
        emit_plugin_host,
    })?;
    let opencode_worker = match (crate::home_dir::agent_home(app.path()), crate::system::windows_home_dir()) {
        (Ok(agent_dir), Ok(home_dir)) => Some(Worker::new("opencode-permissions", move |stop| {
            opencode::watch(&agent_dir, &home_dir, |pause| stop.wait(pause));
        })),
        _ => None,
    };
    background::register(opencode_worker);
    Ok(())
}

pub(crate) fn switched_on() -> bool {
    crate::plugin_kernel::builtins::is_enabled(crate::agent_status::PLUGIN_ID)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn pause() {
    fuyu_kernel::agent_approval::pause();
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn resume() {
    fuyu_kernel::agent_approval::resume();
}

#[tauri::command]
pub fn set_agent_approval_enabled(enabled: bool) -> Result<(), String> {
    set_enabled(enabled)
}

#[tauri::command]
pub fn agent_approval_decide(
    id: u64,
    decision: Decision,
    message: Option<String>,
    answers: Option<Answers>,
) -> Result<(), String> {
    decide_user(id, decision, message, answers)
}

#[tauri::command]
pub fn agent_approval_pending() -> Result<Vec<ApprovalRequest>, String> {
    pending_requests()
}

#[tauri::command]
pub fn get_plugin_approval_grants(window: WebviewWindow) -> Result<Vec<PluginApprovalGrant>, String> {
    list_plugin_grants(window.label())
}

#[tauri::command]
pub fn set_plugin_approval_grant(
    window: WebviewWindow,
    plugin_id: String,
    level: Option<ApprovalGrantLevel>,
) -> Result<Option<PluginApprovalGrant>, String> {
    set_plugin_grant(window.label(), &plugin_id, level)
}

#[tauri::command]
pub fn get_plugin_approval_audit(window: WebviewWindow) -> Result<Vec<PluginApprovalAuditEntry>, String> {
    list_plugin_audit(window.label())
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::agent_approval::set_agent_approval_enabled,
            crate::agent_approval::agent_approval_decide,
            crate::agent_approval::agent_approval_pending,
            crate::agent_approval::get_plugin_approval_grants,
            crate::agent_approval::set_plugin_approval_grant,
            crate::agent_approval::get_plugin_approval_audit,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
