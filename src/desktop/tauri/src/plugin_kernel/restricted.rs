use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use fuyu_kernel::plugin_kernel::restricted as core;
use plugin_base::{Event, HostSpec, HostState, NodeVersion, RpcError, Serve, ServeError, Supervisor, Timing};
use serde_json::{json, Value};

use super::{builtins, builtins_file, containment, HostFiles};
use crate::user_error::UserError;

const PEER_TIMEOUT: Duration = Duration::from_secs(30);
const NET_TIMEOUT: Duration = Duration::from_secs(60);
const CONTROL_TIMEOUT: Duration = Duration::from_secs(5);
const PEER_TOKEN_VARIABLE: &str = "FUYU_PLUGIN_PEER_TOKEN";
const MAX_DETAIL_LINES: usize = 6;
const MAX_DETAIL_CHARS: usize = 1200;

#[derive(Debug, Clone)]
pub(super) struct Launch {
    pub(super) node: PathBuf,
    pub(super) version: NodeVersion,
    pub(super) dir: PathBuf,
    pub(super) files: HostFiles,
    pub(super) env: Vec<(OsString, OsString)>,
}

pub(super) fn to_kernel_launch(launch: &Launch) -> core::Launch {
    core::Launch {
        node: launch.node.clone(),
        version: launch.version,
        dir: launch.dir.clone(),
        files: core::HostFiles {
            script: launch.files.script.clone(),
            builtins: launch.files.builtins.clone(),
            bundled: launch.files.bundled,
        },
        env: launch.env.clone(),
    }
}

struct RunningPlugin {
    generation: u32,
    supervisor: Arc<Supervisor>,
}

static LAUNCH: OnceLock<Launch> = OnceLock::new();
static RUNNING: Mutex<BTreeMap<String, RunningPlugin>> = Mutex::new(BTreeMap::new());

pub(super) fn configure(launch: Launch) {
    let _ = LAUNCH.set(launch);
}

pub(super) use core::{ids_in, prepare_verified_plugin_dirs};

fn args_for_plugin(launch: &Launch, id: &str, locale: &str) -> Result<Vec<OsString>, String> {
    let dev_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    core::args_for_plugin(&to_kernel_launch(launch), id, locale, env!("CARGO_PKG_VERSION"), &dev_root)
}

fn running() -> std::sync::MutexGuard<'static, BTreeMap<String, RunningPlugin>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn observe(event: &Event) {
    match event {
        Event::State(HostState::Ready { ready, .. }) => {
            let ids = ids_in(ready, "restricted");
            let _ = std::thread::Builder::new().name("plugin-host-restricted".into()).spawn(move || apply(ids));
        }
        Event::Notification { method, params } if method == "restricted" => {
            let ids = ids_in(params, "plugins");
            let _ = std::thread::Builder::new().name("plugin-host-restricted".into()).spawn(move || apply(ids));
        }
        Event::Notification { method, params } if method == "peer.push" => {
            let Some(plugin) = params.get("plugin").and_then(Value::as_str).map(str::to_owned) else { return };
            let Some(name) = params.get("name").and_then(Value::as_str).map(str::to_owned) else { return };
            let data = params.get("data").cloned().unwrap_or(Value::Null);
            let target = running().get(&plugin).map(|entry| Arc::clone(&entry.supervisor));
            if let Some(sup) = target {
                let _ = std::thread::Builder::new().name("plugin-host-restricted-push".into()).spawn(move || {
                    let _ = sup.call("peer.push", json!({ "name": name, "data": data }), CONTROL_TIMEOUT);
                });
            }
        }
        Event::State(HostState::Down { .. } | HostState::Stopped) => {
            let _ = std::thread::Builder::new().name("plugin-host-restricted".into()).spawn(stop);
        }
        _ => {}
    }
}

fn note_line(lines: &Mutex<Vec<String>>, line: &str) {
    let trimmed = line.trim();
    if trimmed.is_empty()
        || trimmed.contains("ExperimentalWarning:")
        || trimmed.contains("SecurityWarning:")
        || trimmed.starts_with("(Use `node --trace-warnings")
    {
        return;
    }
    let mut guard = lines.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.len() >= MAX_DETAIL_LINES {
        guard.remove(0);
    }
    guard.push(trimmed.to_owned());
}

fn take_down_summary(lines: &Mutex<Vec<String>>, reason: &str) -> String {
    let mut guard = lines.lock().unwrap_or_else(PoisonError::into_inner);
    if guard.is_empty() {
        return reason.to_owned();
    }
    let detail = guard.drain(..).collect::<Vec<_>>().join("\n");
    let combined = format!("{reason}\n{detail}");
    combined.chars().take(MAX_DETAIL_CHARS).collect()
}

fn tell_main_down(generation: u32, plugin: String, reason: String) {
    let _ = std::thread::Builder::new().name("plugin-host-restricted-down".into()).spawn(move || {
        let Some(main) = super::supervisor().filter(|main| super::ready_generation(main) == Some(generation)) else {
            return;
        };
        if let Err(error) = main.call("peer.down", json!({ "plugin": plugin, "reason": reason }), CONTROL_TIMEOUT) {
            eprintln!("[plugins-v3] could not report restricted host failure to main host: {error}");
        }
    });
}

fn map_rpc_err(error: RpcError) -> ServeError {
    match error {
        RpcError::Remote { code, message, data } => {
            let code_str = code.as_str().map_or_else(|| code.to_string(), str::to_owned);
            let err = ServeError::new(code_str, message);
            match data {
                Some(d) => err.with_data(d),
                None => err,
            }
        }
        other => ServeError::new("peer-gone", other.to_string()),
    }
}

fn call_main_outside_serve(generation: u32, method: &str, params: Value, timeout: Duration) -> Result<Value, ServeError> {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let Some(main) = super::supervisor().filter(|m| super::ready_generation(m) == Some(generation)) else {
                    return Err(ServeError::new("peer-gone", "the main plugin host is not running"));
                };
                main.call(method, params, timeout).map_err(map_rpc_err)
            })
            .join()
            .unwrap_or_else(|_| Err(ServeError::new("failed", "restricted relay thread panicked")))
    })
}

fn build_peer_serve(generation: u32, token: String) -> Result<Arc<Serve>, String> {
    let mut serve = Serve::new();
    let tok_call = token.clone();
    serve.add("peer.call", PEER_TIMEOUT, move |params, _call| {
        call_main_outside_serve(
            generation,
            "peer.rpc",
            json!({
                "token": tok_call,
                "method": params.get("method").cloned().unwrap_or(Value::Null),
                "params": params.get("params").cloned().unwrap_or(Value::Null),
            }),
            PEER_TIMEOUT,
        )
    })?;
    let tok_net = token;
    serve.add("peer.net", NET_TIMEOUT, move |mut params, _call| {
        if let Some(obj) = params.as_object_mut() {
            obj.insert("token".into(), Value::String(tok_net.clone()));
        }
        call_main_outside_serve(generation, "peer.net", params, NET_TIMEOUT)
    })?;
    Ok(Arc::new(serve))
}

fn start_one(main: &Supervisor, generation: u32, launch: &Launch, id: &str, locale: &str) -> Option<RunningPlugin> {
    if let Err(error) = prepare_verified_plugin_dirs(&launch.dir, id) {
        eprintln!("[plugins-v3] refusing restricted host paths for {id}: {error}");
        tell_main_down(generation, id.to_owned(), error);
        return None;
    }
    let peer = match main.call("peer.issue", json!({ "plugin": id, "transport": "rpc" }), CONTROL_TIMEOUT) {
        Ok(peer) => peer,
        Err(error) => {
            eprintln!("[plugins-v3] the main plugin host gave no peer token for {id}: {error:?}");
            return None;
        }
    };
    let Some(token) = peer.get("token").and_then(Value::as_str) else {
        eprintln!("[plugins-v3] the main plugin host answered peer.issue for {id} without a token");
        return None;
    };
    let cli_args = match args_for_plugin(launch, id, locale) {
        Ok(list) => list,
        Err(error) => {
            eprintln!("[plugins-v3] could not build restricted host arguments for {id}: {error}");
            tell_main_down(generation, id.to_owned(), error);
            return None;
        }
    };
    let serve = match build_peer_serve(generation, token.to_owned()) {
        Ok(s) => s,
        Err(error) => {
            tell_main_down(generation, id.to_owned(), error);
            return None;
        }
    };
    let mut env = launch.env.clone();
    env.push((PEER_TOKEN_VARIABLE.into(), token.into()));
    let spec = HostSpec { program: launch.node.clone(), args: cli_args, env, current_dir: None };
    eprintln!("[plugins-v3] starting the restricted plugin host for {id}");
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let owned_id = id.to_owned();
    let label_id = id.to_owned();
    match Supervisor::start_serving(move |_| spec.clone(), containment::shared(), Timing::default(), Some(serve), move |event| match &event {
        Event::State(state) => {
            eprintln!("[plugins-v3] restricted host ({label_id}): {}", super::describe(state));
            match state {
                HostState::Starting { .. } => {
                    lines.lock().unwrap_or_else(PoisonError::into_inner).clear();
                }
                HostState::Ready { .. } => {
                    lines.lock().unwrap_or_else(PoisonError::into_inner).clear();
                    let payload = crate::system::power_mode::host_payload();
                    let _ = std::thread::Builder::new().name("plugin-host-restricted-power".into()).spawn(move || notify_power(payload));
                }
                HostState::Down { reason, .. } => {
                    tell_main_down(generation, owned_id.clone(), take_down_summary(&lines, reason));
                }
                HostState::Stopped => {}
            }
        }
        Event::Stderr(line) => {
            eprintln!("[plugins-v3 restricted {label_id}] {line}");
            note_line(&lines, line);
        }
        Event::Notification { method, params } => {
            eprintln!("[plugins-v3 restricted {label_id} {method}] {params}");
            if method == "fatal" {
                if let Some(message) = params.get("message").and_then(Value::as_str) {
                    for line in message.lines().take(MAX_DETAIL_LINES) {
                        note_line(&lines, line);
                    }
                }
            }
        }
    }) {
        Ok(supervisor) => Some(RunningPlugin { generation, supervisor: Arc::new(supervisor) }),
        Err(error) => {
            eprintln!("[plugins-v3] could not start the restricted plugin host for {id}: {error}");
            tell_main_down(generation, id.to_owned(), error);
            None
        }
    }
}

fn apply(ids: Vec<String>) {
    let Some(main) = super::wait_for_supervisor() else { return };
    let Some(generation) = super::ready_generation(&main) else { return };
    let mut map = running();
    let stale: Vec<String> = map
        .iter()
        .filter(|(id, entry)| entry.generation != generation || !ids.contains(*id))
        .map(|(id, _)| id.clone())
        .collect();
    for id in stale {
        if let Some(old) = map.remove(&id) {
            old.supervisor.stop();
        }
    }
    let Some(launch) = LAUNCH.get().filter(|_| !ids.is_empty()) else { return };
    let locale = super::current_locale();
    for id in ids {
        if map.contains_key(&id) {
            continue;
        }
        if let Some(started) = start_one(&main, generation, launch, &id, &locale) {
            map.insert(id, started);
        }
    }
}

pub(super) fn notify_power(payload: Value) {
    let supervisors: Vec<Arc<Supervisor>> = {
        let guard = running();
        guard.values().map(|entry| Arc::clone(&entry.supervisor)).collect()
    };
    for supervisor in supervisors {
        if matches!(supervisor.state(), HostState::Ready { .. }) {
            if let Err(error) = supervisor.call("power", payload.clone(), CONTROL_TIMEOUT) {
                eprintln!("[plugins-v3] could not update power policy in a restricted plugin host: {error}");
            }
        }
    }
}

pub(super) fn stop() {
    let old: Vec<RunningPlugin> = {
        let mut guard = running();
        std::mem::take(&mut *guard).into_values().collect()
    };
    for entry in old {
        entry.supervisor.stop();
    }
}

#[tauri::command]
pub(crate) async fn set_plugin_trusted(window: tauri::WebviewWindow, id: String, trusted: bool) -> Result<(), UserError> {
    core::require_settings_window(window.label())?;
    let dir = super::PLUGINS_DIR.get().ok_or_else(|| UserError::new("pluginsV3.trust", "The plugin host is not running, so Fuyu cannot change whether this plugin is trusted.").arg("id", id.as_str()))?;
    let file = dir.join(super::CONFIG);
    builtins::rewrite(&file, |detail| UserError::new("pluginsV3.trust", "Fuyu could not change whether this plugin is trusted.").arg("id", id.as_str()).detail(detail), |text| builtins_file::set_trusted(text, &id, trusted))
}

#[cfg(test)]
#[path = "restricted_tests.rs"]
mod tests;
