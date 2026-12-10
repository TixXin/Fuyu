use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use plugin_base::{Event, HostSpec, HostState, NodeVersion, Supervisor, Timing};
use serde_json::Value;

use super::{builtins, builtins_file, containment, HostFiles};
use crate::user_error::UserError;

const PEER_TIMEOUT: Duration = Duration::from_secs(5);
const OLD_SPACE_MB: u32 = 96;
const PEER_TOKEN_VARIABLE: &str = "FUYU_PLUGIN_PEER_TOKEN";
const NET_SINCE: NodeVersion = NodeVersion(25, 0, 0);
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

struct Running {
    generation: u32,
    ids: Vec<String>,
    supervisor: Arc<Supervisor>,
}

static LAUNCH: OnceLock<Launch> = OnceLock::new();
static RUNNING: Mutex<Option<Running>> = Mutex::new(None);

pub(super) fn configure(launch: Launch) {
    let _ = LAUNCH.set(launch);
}

fn valid_id(id: &str) -> bool {
    let parts: Vec<&str> = id.split('/').collect();
    let shaped = parts.len() == 1 || (parts.len() == 2 && parts[0].starts_with('@'));
    shaped && parts.iter().all(|part| !part.is_empty() && *part != "." && *part != ".." && part.chars().all(|c| c.is_ascii_alphanumeric() || "@._-".contains(c)))
}

pub(super) fn ids_in(value: &Value, key: &str) -> Vec<String> {
    let mut ids: Vec<String> = value.get(key).and_then(Value::as_array).map(|list| list.iter().filter_map(Value::as_str).filter(|id| valid_id(id)).map(str::to_owned).collect()).unwrap_or_default();
    ids.sort();
    ids.dedup();
    ids
}

fn under(root: &Path, id: &str) -> PathBuf {
    id.split('/').fold(root.to_path_buf(), |path, part| path.join(part))
}

pub(super) fn host_root(files: &HostFiles) -> PathBuf {
    if files.bundled {
        files.script.parent().and_then(Path::parent).map_or_else(|| files.script.clone(), Path::to_path_buf)
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
    }
}

pub(super) fn plain_path(path: &Path) -> PathBuf {
    let Some(text) = path.to_str() else {
        return path.to_path_buf();
    };
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return PathBuf::from(format!(r"\\{rest}"));
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return PathBuf::from(rest);
        }
    }
    path.to_path_buf()
}

fn canonical_variant(path: &Path) -> Option<PathBuf> {
    if !path.is_absolute() {
        return None;
    }
    let resolved = match std::fs::canonicalize(path) {
        Ok(found) => plain_path(&found),
        Err(_) => {
            let mut found = None;
            for ancestor in path.ancestors().skip(1) {
                if let Ok(canon) = std::fs::canonicalize(ancestor) {
                    if let Ok(tail) = path.strip_prefix(ancestor) {
                        found = Some(plain_path(&canon).join(tail));
                    }
                    break;
                }
            }
            found?
        }
    };
    (resolved != path).then_some(resolved)
}

fn flag(name: &str, path: &Path) -> OsString {
    let mut text = OsString::from(format!("--{name}="));
    text.push(path.as_os_str());
    text
}

fn push_unique(args: &mut Vec<OsString>, arg: OsString) {
    if !args.contains(&arg) {
        args.push(arg);
    }
}

fn grant(args: &mut Vec<OsString>, name: &str, path: &Path) {
    let plain = plain_path(path);
    push_unique(args, flag(name, &plain));
    if let Some(real) = canonical_variant(&plain) {
        push_unique(args, flag(name, &real));
    }
}

pub(super) fn args(launch: &Launch, ids: &[String], port: u64, locale: &str) -> Vec<OsString> {
    let raw_dir = plain_path(&launch.dir);
    let dir = canonical_variant(&raw_dir).unwrap_or_else(|| raw_dir.clone());
    let mut args: Vec<OsString> = vec![
        "--disallow-code-generation-from-strings".into(),
        "--max-semi-space-size=2".into(),
        format!("--max-old-space-size={OLD_SPACE_MB}").into(),
        launch.version.permission_flag().into(),
    ];
    if launch.files.bundled {
        args.push("--no-experimental-strip-types".into());
    }
    grant(&mut args, "allow-fs-read", &host_root(&launch.files));
    grant(&mut args, "allow-fs-read", &raw_dir.join(super::CONFIG));
    for id in ids {
        grant(&mut args, "allow-fs-read", &under(&raw_dir.join("packages"), id));
        let data = under(&raw_dir.join("data"), id);
        grant(&mut args, "allow-fs-read", &data);
        grant(&mut args, "allow-fs-write", &data);
    }
    for ancestor in raw_dir.ancestors() {
        push_unique(&mut args, flag("allow-fs-read", &ancestor.join("package.json")));
    }
    if dir != raw_dir {
        for ancestor in dir.ancestors() {
            push_unique(&mut args, flag("allow-fs-read", &ancestor.join("package.json")));
        }
    }
    if launch.version >= NET_SINCE {
        args.push("--allow-net".into());
    }
    let script = canonical_variant(&launch.files.script).unwrap_or_else(|| plain_path(&launch.files.script));
    args.extend([
        script.into_os_string(),
        "--dir".into(),
        dir.into_os_string(),
        "--tier".into(),
        "restricted".into(),
        "--peer-port".into(),
        port.to_string().into(),
        "--app-version".into(),
        env!("CARGO_PKG_VERSION").into(),
        "--locale".into(),
        locale.into(),
    ]);
    args
}

fn running() -> std::sync::MutexGuard<'static, Option<Running>> {
    RUNNING.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) fn observe(event: &Event) {
    let ids = match event {
        Event::State(HostState::Ready { ready, .. }) => ids_in(ready, "restricted"),
        Event::Notification { method, params } if method == "restricted" => ids_in(params, "plugins"),
        Event::State(HostState::Down { .. } | HostState::Stopped) => {
            let _ = std::thread::Builder::new().name("plugin-host-restricted".into()).spawn(stop);
            return;
        }
        _ => return,
    };
    let _ = std::thread::Builder::new().name("plugin-host-restricted".into()).spawn(move || apply(ids));
}

fn note_line(lines: &Mutex<Vec<String>>, line: &str) {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.contains("ExperimentalWarning:") || trimmed.starts_with("(Use `node --trace-warnings") {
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

fn tell_main_down(generation: u32, reason: String) {
    let _ = std::thread::Builder::new().name("plugin-host-restricted-down".into()).spawn(move || {
        let Some(main) = super::supervisor().filter(|main| super::ready_generation(main) == Some(generation)) else {
            return;
        };
        if let Err(error) = main.call("peer.down", serde_json::json!({ "reason": reason }), PEER_TIMEOUT) {
            eprintln!("[plugins-v3] could not report restricted host failure to main host: {error}");
        }
    });
}

fn apply(ids: Vec<String>) {
    let Some(main) = super::wait_for_supervisor() else { return };
    let Some(generation) = super::ready_generation(&main) else { return };
    let mut slot = running();
    if slot.as_ref().is_some_and(|current| current.generation == generation && current.ids == ids) {
        return;
    }
    if let Some(old) = slot.take() {
        old.supervisor.stop();
    }
    let Some(launch) = LAUNCH.get().filter(|_| !ids.is_empty()) else { return };
    for id in &ids {
        if let Err(error) = std::fs::create_dir_all(under(&launch.dir.join("data"), id)) {
            eprintln!("[plugins-v3] could not create the data folder of {id} for the restricted host: {error}");
        }
    }
    let peer = match main.call("peer.issue", Value::Null, PEER_TIMEOUT) {
        Ok(peer) => peer,
        Err(error) => return eprintln!("[plugins-v3] the main plugin host gave no peer token: {error:?}"),
    };
    let (Some(port), Some(token)) = (peer.get("port").and_then(Value::as_u64), peer.get("token").and_then(Value::as_str)) else {
        return eprintln!("[plugins-v3] the main plugin host answered peer.issue without a port and token");
    };
    let mut env = launch.env.clone();
    env.push((PEER_TOKEN_VARIABLE.into(), token.into()));
    let spec = HostSpec { program: launch.node.clone(), args: args(launch, &ids, port, &super::current_locale()), env, current_dir: None };
    eprintln!("[plugins-v3] starting the restricted plugin host for {}", ids.join(", "));
    let lines = Arc::new(Mutex::new(Vec::<String>::new()));
    match Supervisor::start(spec, containment::shared(), Timing::default(), move |event| match &event {
        Event::State(state) => {
            eprintln!("[plugins-v3] restricted host: {}", super::describe(state));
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
                    tell_main_down(generation, take_down_summary(&lines, reason));
                }
                HostState::Stopped => {}
            }
        }
        Event::Stderr(line) => {
            eprintln!("[plugins-v3 restricted] {line}");
            note_line(&lines, line);
        }
        Event::Notification { method, params } => {
            eprintln!("[plugins-v3 restricted {method}] {params}");
            if method == "fatal" {
                if let Some(message) = params.get("message").and_then(Value::as_str) {
                    for line in message.lines().take(MAX_DETAIL_LINES) {
                        note_line(&lines, line);
                    }
                }
            }
        }
    }) {
        Ok(supervisor) => *slot = Some(Running { generation, ids, supervisor: Arc::new(supervisor) }),
        Err(error) => {
            eprintln!("[plugins-v3] could not start the restricted plugin host: {error}");
            tell_main_down(generation, error);
        }
    }
}

pub(super) fn notify_power(payload: Value) {
    let supervisor = {
        let guard = running();
        guard.as_ref().map(|entry| Arc::clone(&entry.supervisor))
    };
    let Some(supervisor) = supervisor else { return };
    if matches!(supervisor.state(), HostState::Ready { .. }) {
        if let Err(error) = supervisor.call("power", payload, PEER_TIMEOUT) {
            eprintln!("[plugins-v3] could not update power policy in the restricted plugin host: {error}");
        }
    }
}

pub(super) fn stop() {
    let old = running().take();
    if let Some(old) = old {
        old.supervisor.stop();
    }
}

#[tauri::command]
pub(crate) async fn set_plugin_trusted(id: String, trusted: bool) -> Result<(), UserError> {
    let dir = super::PLUGINS_DIR.get().ok_or_else(|| UserError::new("pluginsV3.trust", "The plugin host is not running, so Fuyu cannot change whether this plugin is trusted.").arg("id", id.as_str()))?;
    let file = dir.join(super::CONFIG);
    builtins::rewrite(&file, |detail| UserError::new("pluginsV3.trust", "Fuyu could not change whether this plugin is trusted.").arg("id", id.as_str()).detail(detail), |text| builtins_file::set_trusted(text, &id, trusted))
}

#[cfg(test)]
#[path = "restricted_tests.rs"]
mod tests;
