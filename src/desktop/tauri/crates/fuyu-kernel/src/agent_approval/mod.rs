mod always_allow;
pub mod audience;
pub mod commands;
pub mod compat;
pub mod config;
pub mod decision;
mod external;
pub mod grants;
#[cfg(test)]
mod grants_tests;
pub mod host;
pub(crate) mod hook_auth;
#[cfg(test)]
mod hook_auth_tests;
mod http;
pub mod lane_file;
pub mod opencode;
pub mod question;
pub mod queue;
mod rule_text;
pub mod server;
pub mod session_allow;
mod session_commands;
mod session_paths;
mod session_tools;
pub mod submit;
#[cfg(test)]
mod tests;
mod waiting;

use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, AtomicU16, Ordering},
        Arc, Mutex, OnceLock, PoisonError,
    },
    time::Duration,
};

use serde_json::Value;

pub use audience::Audience;
pub use compat::Reply;
pub use decision::{can_approve_provider, Agent, Answers, Decision, Kind};
pub use grants::{ApprovalGrantLevel, GrantStore, PluginApprovalAuditEntry, PluginApprovalGrant};
pub use opencode::{service_state as opencode_service_state, ServiceState as OpencodeService};
pub use queue::{ApprovalRequest, CloseReason, DecidedBy, Outcome};
pub use server::ApprovalEvent;
use server::Shared;

pub const REQUESTED_EVENT: &str = "agent-approval-requested";
pub const CLOSED_EVENT: &str = "agent-approval-closed";
const WAIT_LIMIT: Duration = Duration::from_secs(120);
const RESUME_TRIES: u32 = 25;
const RESUME_PAUSE: Duration = Duration::from_millis(200);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalServeError {
    pub code: &'static str,
    pub message: String,
}

impl ApprovalServeError {
    pub fn new(code: &'static str, message: impl Into<String>) -> Self {
        Self { code, message: message.into() }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalEndpoint {
    pub port: u16,
    pub token: String,
}

#[derive(Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ClosedPayload {
    pub id: u64,
    pub reason: CloseReason,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decision: Option<Decision>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<DecidedBy>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request: Option<ApprovalRequest>,
}

pub enum ApprovalNotification {
    Requested(ApprovalRequest),
    Closed(ClosedPayload),
}

pub struct ServiceEnv {
    pub config_path: PathBuf,
    pub resolve_port: Box<dyn Fn(u16, u16) -> u16>,
    pub switched_on: fn() -> bool,
    pub dev_lane: fn() -> Option<u32>,
    pub real_home: fn() -> Option<PathBuf>,
    pub yielding: fn() -> bool,
    pub audience: Arc<dyn Audience>,
    pub on_notification: Arc<dyn Fn(ApprovalNotification) + Send + Sync>,
    pub emit_grants: Arc<dyn Fn(Vec<PluginApprovalGrant>) + Send + Sync>,
    pub emit_plugin_host: Arc<dyn Fn(&'static str, Value) + Send + Sync>,
}

struct Service {
    shared: Arc<Shared>,
    grants: Mutex<GrantStore>,
    emit_grants: Arc<dyn Fn(Vec<PluginApprovalGrant>) + Send + Sync>,
    emit_plugin_host: Arc<dyn Fn(&'static str, Value) + Send + Sync>,
    switched_on: fn() -> bool,
    dev_lane: fn() -> Option<u32>,
    real_home: fn() -> Option<PathBuf>,
    yielding: fn() -> bool,
    port: AtomicU16,
    token: String,
    path: PathBuf,
    own: Mutex<Option<server::Listener>>,
}

static SERVICE: OnceLock<Service> = OnceLock::new();
static WANTED: AtomicBool = AtomicBool::new(false);

pub fn init_service(env: ServiceEnv) -> Result<(), String> {
    if let Some(home) = (env.real_home)() {
        lane_file::prune_dead(&home);
    }
    let path = env.config_path;
    let (mut saved, mut changed) = config::load_config(&path)?;
    let own_port = (env.resolve_port)(saved.port, config::PREFERRED_PORT);
    if own_port != saved.port {
        saved.port = own_port;
        changed = true;
    }
    let app_dir = path.parent().map(PathBuf::from);
    let on_notification = env.on_notification;
    let notify: server::Notify = Arc::new(move |event| {
        host::notify_event(&event);
        match event {
            ApprovalEvent::Requested(request) => {
                if let Some(dir) = &app_dir {
                    waiting::note(dir, &request);
                }
                on_notification(ApprovalNotification::Requested(request));
            }
            ApprovalEvent::Closed { id, reason, decision, decided_by, request } => {
                if let Some(dir) = &app_dir {
                    waiting::clear(dir, id);
                }
                let is_plugin = matches!(decided_by, Some(DecidedBy::Plugin { .. }));
                let payload = if is_plugin {
                    ClosedPayload { id, reason, decision, decided_by, request }
                } else {
                    ClosedPayload { id, reason, decision: None, decided_by: None, request: None }
                };
                on_notification(ApprovalNotification::Closed(payload));
            }
        }
    });
    let shared = server::new_shared_for(env.audience, WAIT_LIMIT, notify);
    let exposed_path = path.clone();
    shared.on_plaintext(Box::new(move || {
        if let Err(error) = config::note_plaintext_use(&exposed_path) {
            eprintln!("{error}");
        }
    }));
    if changed {
        config::save_config(&path, &saved)?;
    }
    let grants_path = path
        .parent()
        .map_or_else(|| PathBuf::from(grants::GRANTS_FILE_NAME), |dir| dir.join(grants::GRANTS_FILE_NAME));
    let _ = SERVICE.set(Service {
        shared,
        grants: Mutex::new(GrantStore::load(grants_path)),
        emit_grants: env.emit_grants,
        emit_plugin_host: env.emit_plugin_host,
        switched_on: env.switched_on,
        dev_lane: env.dev_lane,
        real_home: env.real_home,
        yielding: env.yielding,
        port: AtomicU16::new(saved.port),
        token: saved.token,
        path,
        own: Mutex::new(None),
    });
    if let Some(service) = SERVICE.get() {
        service.shared.set_enabled(WANTED.load(Ordering::SeqCst));
    }
    Ok(())
}

pub(crate) fn emit_to_plugin_host(name: &'static str, payload: Value) {
    if let Some(service) = SERVICE.get() {
        (service.emit_plugin_host)(name, payload);
    }
}

pub fn switched_on() -> bool {
    SERVICE.get().is_some_and(|service| (service.switched_on)())
}

fn stays_quiet(service: &Service) -> bool {
    (service.dev_lane)().is_none() && (service.yielding)()
}

fn listen_on(service: &Service, listener: server::Listener) -> server::Listener {
    if listener.port() != service.port.load(Ordering::SeqCst) {
        service.port.store(listener.port(), Ordering::SeqCst);
        let moved = config::ApprovalConfig {
            port: listener.port(),
            token: service.token.clone(),
            signed_only: !service.shared.plaintext_seen(),
        };
        if let Err(error) = config::save_config(&service.path, &moved) {
            eprintln!("{error}");
        }
    }
    announce(service, listener.port(), &service.token);
    listener
}

fn announce(service: &Service, port: u16, token: &str) {
    let (Some(lane), Some(home)) = ((service.dev_lane)(), (service.real_home)()) else { return };
    if let Err(error) = lane_file::write(&home, lane, port, token) {
        eprintln!("{error}");
    }
}

fn withdraw(service: &Service) {
    if let (Some(lane), Some(home)) = ((service.dev_lane)(), (service.real_home)()) {
        lane_file::remove(&home, lane);
    }
}

pub fn start_serving() -> Result<(), String> {
    let service = service()?;
    service.shared.reopen();
    if stays_quiet(service) {
        return Ok(());
    }
    let mut own = service.own.lock().unwrap_or_else(PoisonError::into_inner);
    if own.is_none() {
        let listener = server::serve(&service.shared, service.port.load(Ordering::SeqCst), true, &service.token)?;
        *own = Some(listen_on(service, listener));
    }
    Ok(())
}

pub fn stop_serving() {
    let Some(service) = SERVICE.get() else { return };
    service.shared.shut_down();
    let own = service.own.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(listener) = own {
        withdraw(service);
        listener.stop();
    }
}

pub fn serving() -> bool {
    SERVICE.get().is_some_and(|service| {
        service.own.lock().unwrap_or_else(PoisonError::into_inner).is_some()
    })
}

pub fn pause() {
    let Some(service) = SERVICE.get() else { return };
    let listener = service.own.lock().unwrap_or_else(PoisonError::into_inner).take();
    if let Some(listener) = listener {
        withdraw(service);
        listener.stop();
    }
}

pub fn resume() {
    let Some(service) = SERVICE.get() else { return };
    if !(service.switched_on)() {
        return;
    }
    let mut own = service.own.lock().unwrap_or_else(PoisonError::into_inner);
    if own.is_some() {
        return;
    }
    let port = service.port.load(Ordering::SeqCst);
    let listener = (0..RESUME_TRIES)
        .find_map(|attempt| {
            if attempt > 0 {
                std::thread::sleep(RESUME_PAUSE);
            }
            server::serve(&service.shared, port, false, &service.token).ok()
        })
        .or_else(|| server::serve(&service.shared, port, true, &service.token).ok());
    let Some(listener) = listener else {
        eprintln!("could not start the agent approval endpoint again");
        return;
    };
    *own = Some(listen_on(service, listener));
}

pub fn shutdown() {
    if let Some(service) = SERVICE.get() {
        service.shared.shut_down();
        withdraw(service);
    }
}

pub fn endpoint() -> Option<ApprovalEndpoint> {
    SERVICE.get().map(|service| ApprovalEndpoint {
        port: service.port.load(Ordering::SeqCst),
        token: service.token.clone(),
    })
}

fn hook_endpoint() -> Option<ApprovalEndpoint> {
    let service = SERVICE.get()?;
    let release = || (service.real_home)().and_then(|home| config::read_config(&home.join(config::CONFIG_FILE_NAME)));
    endpoint_for_hooks(endpoint(), (service.dev_lane)().is_some(), release)
}

pub(crate) fn endpoint_for_hooks(
    own: Option<ApprovalEndpoint>,
    development: bool,
    release: impl FnOnce() -> Option<config::ApprovalConfig>,
) -> Option<ApprovalEndpoint> {
    let own = own?;
    if !development {
        return Some(own);
    }
    release().map(|config| ApprovalEndpoint { port: config.port, token: config.token })
}

pub fn hook_endpoint_unknown() -> bool {
    endpoint().is_some() && hook_endpoint().is_none()
}

pub fn hook_token() -> Option<String> {
    hook_endpoint().map(|endpoint| endpoint.token)
}

pub fn remote_hook_token(host: &str) -> Option<String> {
    SERVICE.get().map(|service| config::remote_token(&service.token, host))
}

pub fn hook_url(agent: Agent) -> Option<String> {
    hook_endpoint().map(|endpoint| format!("http://127.0.0.1:{}{}", endpoint.port, agent.path()))
}

pub fn question_hook_url() -> Option<String> {
    hook_endpoint().map(|endpoint| format!("http://127.0.0.1:{}{}", endpoint.port, decision::QUESTION_PATH))
}

pub fn activity_hook_url() -> Option<String> {
    hook_endpoint().map(|endpoint| format!("http://127.0.0.1:{}{}", endpoint.port, decision::ACTIVITY_PATH))
}

fn service() -> Result<&'static Service, String> {
    SERVICE.get().ok_or_else(|| "The approval endpoint is not running.".to_string())
}

pub fn set_enabled(enabled: bool) -> Result<(), String> {
    WANTED.store(enabled, Ordering::SeqCst);
    if let Some(service) = SERVICE.get() {
        service.shared.set_enabled(enabled);
    }
    Ok(())
}

pub fn decide_user(
    id: u64,
    decision: Decision,
    message: Option<String>,
    answers: Option<Answers>,
) -> Result<(), String> {
    service()?.shared.decide(id, Outcome::user(decision, message, answers))
}

pub fn has_pending() -> bool {
    SERVICE.get().is_some_and(|service| !service.shared.pending().is_empty())
}

pub fn pending_requests() -> Result<Vec<ApprovalRequest>, String> {
    Ok(service()?.shared.pending())
}

pub fn list_plugin_grants(window_label: &str) -> Result<Vec<PluginApprovalGrant>, String> {
    grants::authorize_read_window(window_label, false)?;
    let store = service()?.grants.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.list())
}

pub fn set_plugin_grant(
    window_label: &str,
    plugin_id: &str,
    level: Option<ApprovalGrantLevel>,
) -> Result<Option<PluginApprovalGrant>, String> {
    grants::authorize_grant_window(window_label, level.is_some())?;
    let svc = service()?;
    let mut store = svc.grants.lock().unwrap_or_else(PoisonError::into_inner);
    let updated = store.set(plugin_id, level, grants::unix_millis());
    let all = store.list();
    drop(store);
    (svc.emit_grants)(all);
    updated
}

pub fn list_plugin_audit(window_label: &str) -> Result<Vec<PluginApprovalAuditEntry>, String> {
    grants::authorize_read_window(window_label, true)?;
    let store = service()?.grants.lock().unwrap_or_else(PoisonError::into_inner);
    Ok(store.audit())
}
