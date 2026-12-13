use std::{
    collections::BTreeMap,
    ffi::OsString,
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use plugin_base::{Event, HostSpec, HostState, RpcError, Serve, ServeError, Supervisor, Timing};
use serde_json::{json, Value};

use super::{
    containment,
    restricted::{ids_in, plain_path, valid_id, Launch},
};

const ISOLATED_TIMEOUT: Duration = Duration::from_secs(30);
const NET_TIMEOUT: Duration = Duration::from_secs(60);
const OLD_SPACE_MB: u32 = 192;
const TOKEN_VARIABLE: &str = "FUYU_PLUGIN_PEER_TOKEN";
const MAX_DETAIL_LINES: usize = 6;
const MAX_DETAIL_CHARS: usize = 1200;

struct RunningIsolated {
    generation: u32,
    supervisor: Arc<Supervisor>,
}

static LAUNCH: OnceLock<Launch> = OnceLock::new();
static RUNNING: Mutex<BTreeMap<String, RunningIsolated>> = Mutex::new(BTreeMap::new());

pub(super) fn configure(launch: Launch) {
    let _ = LAUNCH.set(launch);
}

fn running() -> std::sync::MutexGuard<'static, BTreeMap<String, RunningIsolated>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn args_for_isolated(launch: &Launch, id: &str, locale: &str) -> Result<Vec<OsString>, String> {
    if !valid_id(id) {
        return Err(format!("refusing invalid isolated plugin id {id:?}"));
    }
    let dir = plain_path(&launch.dir);
    if dir.as_os_str().is_empty() || !dir.is_absolute() {
        return Err(format!("refusing non-absolute plugins directory {:?}", launch.dir));
    }
    let mut args: Vec<OsString> = vec![
        "--disallow-code-generation-from-strings".into(),
        "--max-semi-space-size=2".into(),
        format!("--max-old-space-size={OLD_SPACE_MB}").into(),
    ];
    if launch.files.bundled {
        args.push("--no-experimental-strip-types".into());
    }
    args.extend([
        plain_path(&launch.files.script).into_os_string(),
        "--dir".into(),
        dir.into_os_string(),
        "--tier".into(),
        "process".into(),
        "--plugin".into(),
        id.into(),
        "--peer-rpc".into(),
        "--app-version".into(),
        env!("CARGO_PKG_VERSION").into(),
        "--locale".into(),
        locale.into(),
    ]);
    Ok(args)
}

pub(super) fn classify_down_kind(reason: &str, detail: &str) -> &'static str {
    let combined = format!("{reason}\n{detail}").to_lowercase();
    if combined.contains("did not answer") && combined.contains("heartbeat") {
        "hang"
    } else if combined.contains("out of memory") || combined.contains("allocation failed") {
        "oom"
    } else {
        "crash"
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

fn take_detail(lines: &Mutex<Vec<String>>) -> String {
    let mut guard = lines.lock().unwrap_or_else(PoisonError::into_inner);
    guard.drain(..).collect::<Vec<_>>().join("\n")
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
            .unwrap_or_else(|_| Err(ServeError::new("failed", "isolated relay thread panicked")))
    })
}

fn build_serve(generation: u32, token: String) -> Result<Arc<Serve>, String> {
    let mut serve = Serve::new();
    let tok_call = token.clone();
    serve.add("isolated.call", ISOLATED_TIMEOUT, move |params, _call| {
        call_main_outside_serve(
            generation,
            "isolated.rpc",
            json!({
                "token": tok_call,
                "method": params.get("method").cloned().unwrap_or(Value::Null),
                "params": params.get("params").cloned().unwrap_or(Value::Null),
            }),
            ISOLATED_TIMEOUT,
        )
    })?;
    let tok_net = token;
    serve.add("isolated.net", NET_TIMEOUT, move |mut params, _call| {
        if let Some(obj) = params.as_object_mut() {
            obj.insert("token".into(), Value::String(tok_net.clone()));
        }
        call_main_outside_serve(generation, "isolated.net", params, NET_TIMEOUT)
    })?;
    Ok(Arc::new(serve))
}

fn handle_down(generation: u32, plugin: String, reason: String, detail: String) {
    let kind = classify_down_kind(&reason, &detail);
    let summary: String = if detail.is_empty() {
        reason
    } else {
        format!("{reason}\n{detail}")
    }
    .chars()
    .take(MAX_DETAIL_CHARS)
    .collect();

    let _ = std::thread::Builder::new().name("plugin-host-isolated-down".into()).spawn(move || {
        let stale = {
            let mut guard = running();
            guard.remove(&plugin)
        };
        if let Some(entry) = stale {
            entry.supervisor.stop();
        }
        let Some(main) = super::supervisor().filter(|m| super::ready_generation(m) == Some(generation)) else {
            return;
        };
        if let Err(error) = main.call(
            "isolated.down",
            json!({ "plugin": plugin, "kind": kind, "reason": summary }),
            Duration::from_secs(5),
        ) {
            eprintln!("[plugins-v3] could not report isolated plugin failure to main host: {error}");
        }
    });
}

fn start_one(main: &Supervisor, generation: u32, launch: &Launch, id: &str, locale: &str) -> Option<RunningIsolated> {
    let issued = match main.call("isolated.issue", json!({ "plugin": id }), Duration::from_secs(5)) {
        Ok(val) => val,
        Err(error) => {
            eprintln!("[plugins-v3] the main plugin host gave no isolated token for {id}: {error:?}");
            return None;
        }
    };
    let Some(token) = issued.get("token").and_then(Value::as_str) else {
        eprintln!("[plugins-v3] the main plugin host answered isolated.issue for {id} without a token");
        return None;
    };
    let cli_args = match args_for_isolated(launch, id, locale) {
        Ok(list) => list,
        Err(error) => {
            handle_down(generation, id.to_owned(), error, String::new());
            return None;
        }
    };
    let serve = match build_serve(generation, token.to_owned()) {
        Ok(s) => s,
        Err(error) => {
            handle_down(generation, id.to_owned(), error, String::new());
            return None;
        }
    };
    let mut env = launch.env.clone();
    env.push((TOKEN_VARIABLE.into(), token.into()));
    let spec = HostSpec { program: launch.node.clone(), args: cli_args, env, current_dir: None };
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    let owned_id = id.to_owned();
    let label_id = id.to_owned();
    match Supervisor::start_serving(
        move |_| spec.clone(),
        containment::shared(),
        Timing::default(),
        Some(serve),
        move |event| match &event {
            Event::State(state) => match state {
                HostState::Starting { .. } => {
                    lines.lock().unwrap_or_else(PoisonError::into_inner).clear();
                }
                HostState::Ready { .. } => {
                    lines.lock().unwrap_or_else(PoisonError::into_inner).clear();
                    let payload = crate::system::power_mode::host_payload();
                    let _ = std::thread::Builder::new().name("plugin-host-isolated-power".into()).spawn(move || notify_power(payload));
                }
                HostState::Down { reason, .. } => {
                    let detail = take_detail(&lines);
                    handle_down(generation, owned_id.clone(), reason.clone(), detail);
                }
                HostState::Stopped => {}
            },
            Event::Stderr(line) => {
                eprintln!("[plugins-v3 isolated {label_id}] {line}");
                note_line(&lines, line);
            }
            Event::Notification { method, params } => {
                if method == "fatal" {
                    if let Some(message) = params.get("message").and_then(Value::as_str) {
                        for line in message.lines().take(MAX_DETAIL_LINES) {
                            note_line(&lines, line);
                        }
                    }
                }
            }
        },
    ) {
        Ok(supervisor) => Some(RunningIsolated { generation, supervisor: Arc::new(supervisor) }),
        Err(error) => {
            handle_down(generation, id.to_owned(), error, String::new());
            None
        }
    }
}

pub(super) fn observe(event: &Event) {
    match event {
        Event::State(HostState::Ready { ready, .. }) => {
            let ids = ids_in(ready, "isolated");
            let _ = std::thread::Builder::new().name("plugin-host-isolated".into()).spawn(move || apply(ids));
        }
        Event::Notification { method, params } if method == "isolated" => {
            let ids = ids_in(params, "plugins");
            let _ = std::thread::Builder::new().name("plugin-host-isolated".into()).spawn(move || apply(ids));
        }
        Event::Notification { method, params } if method == "isolated.push" => {
            let Some(plugin) = params.get("plugin").and_then(Value::as_str).map(str::to_owned) else { return };
            let Some(name) = params.get("name").and_then(Value::as_str).map(str::to_owned) else { return };
            let data = params.get("data").cloned().unwrap_or(Value::Null);
            let target = running().get(&plugin).map(|entry| Arc::clone(&entry.supervisor));
            if let Some(sup) = target {
                let _ = std::thread::Builder::new().name("plugin-host-isolated-push".into()).spawn(move || {
                    let _ = sup.call("isolated.push", json!({ "name": name, "data": data }), Duration::from_secs(5));
                });
            }
        }
        Event::State(HostState::Down { .. } | HostState::Stopped) => {
            let _ = std::thread::Builder::new().name("plugin-host-isolated-stop".into()).spawn(stop);
        }
        _ => {}
    }
}

fn apply(ids: Vec<String>) {
    let Some(main) = super::wait_for_supervisor() else { return };
    let Some(generation) = super::ready_generation(&main) else { return };
    let stale: Vec<RunningIsolated> = {
        let mut map = running();
        let keys: Vec<String> = map
            .iter()
            .filter(|(id, entry)| entry.generation != generation || !ids.contains(*id))
            .map(|(id, _)| id.clone())
            .collect();
        keys.into_iter().filter_map(|k| map.remove(&k)).collect()
    };
    for old in stale {
        old.supervisor.stop();
    }
    let Some(launch) = LAUNCH.get().filter(|_| !ids.is_empty()) else { return };
    let locale = super::current_locale();
    for id in ids {
        if running().contains_key(&id) {
            continue;
        }
        if let Some(started) = start_one(&main, generation, launch, &id, &locale) {
            running().insert(id, started);
        }
    }
}

pub(super) fn notify_power(payload: Value) {
    let supervisors: Vec<Arc<Supervisor>> = running().values().map(|e| Arc::clone(&e.supervisor)).collect();
    for sup in supervisors {
        if matches!(sup.state(), HostState::Ready { .. }) {
            let _ = sup.call("power", payload.clone(), Duration::from_secs(5));
        }
    }
}

pub(super) fn stop() {
    let old: Vec<RunningIsolated> = {
        let mut guard = running();
        std::mem::take(&mut *guard).into_values().collect()
    };
    for entry in old {
        entry.supervisor.stop();
    }
}

#[cfg(test)]
#[path = "isolated_tests.rs"]
mod tests;
