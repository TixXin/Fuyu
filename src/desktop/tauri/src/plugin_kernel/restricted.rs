use std::{
    collections::BTreeMap,
    ffi::OsString,
    path::{Component, Path, PathBuf},
    sync::{Arc, Mutex, OnceLock, PoisonError},
    time::Duration,
};

use plugin_base::{Event, HostSpec, HostState, NodeVersion, RpcError, Serve, ServeError, Supervisor, Timing};
use serde_json::{json, Value};

use super::{builtins, builtins_file, containment, HostFiles};
use crate::user_error::UserError;

const PEER_TIMEOUT: Duration = Duration::from_secs(30);
const NET_TIMEOUT: Duration = Duration::from_secs(60);
const CONTROL_TIMEOUT: Duration = Duration::from_secs(5);
const OLD_SPACE_MB: u32 = 96;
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

struct RunningPlugin {
    generation: u32,
    supervisor: Arc<Supervisor>,
}

static LAUNCH: OnceLock<Launch> = OnceLock::new();
static RUNNING: Mutex<BTreeMap<String, RunningPlugin>> = Mutex::new(BTreeMap::new());

pub(super) fn configure(launch: Launch) {
    let _ = LAUNCH.set(launch);
}

pub(super) fn valid_id(id: &str) -> bool {
    let plain_part = |part: &str| {
        !part.is_empty()
            && part != "."
            && part != ".."
            && !part.ends_with('.')
            && !part.contains('~')
            && part.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
    };
    let parts: Vec<&str> = id.split('/').collect();
    match parts.as_slice() {
        [single] => plain_part(single),
        [scope, name] => scope.strip_prefix('@').is_some_and(plain_part) && plain_part(name),
        _ => false,
    }
}

pub(super) fn ids_in(value: &Value, key: &str) -> Vec<String> {
    let mut ids: Vec<String> = value
        .get(key)
        .and_then(Value::as_array)
        .map(|list| list.iter().filter_map(Value::as_str).filter(|id| valid_id(id)).map(str::to_owned).collect())
        .unwrap_or_default();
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

fn normalized_components(path: &Path, case_insensitive: bool) -> Option<Vec<String>> {
    let plain = plain_path(path);
    let mut list = Vec::new();
    for component in plain.components() {
        match component {
            Component::Prefix(prefix) => {
                let text = prefix.as_os_str().to_str()?;
                list.push(if case_insensitive { text.to_lowercase() } else { text.to_owned() });
            }
            Component::RootDir => list.push("/".into()),
            Component::Normal(seg) => {
                let text = seg.to_str()?;
                list.push(if case_insensitive { text.to_lowercase() } else { text.to_owned() });
            }
            Component::CurDir => {}
            Component::ParentDir => return None,
        }
    }
    Some(list)
}

pub(super) fn is_strictly_inside(child: &Path, parent: &Path, case_insensitive: bool) -> bool {
    let (Some(child_parts), Some(parent_parts)) = (normalized_components(child, case_insensitive), normalized_components(parent, case_insensitive)) else {
        return false;
    };
    child_parts.len() > parent_parts.len() && child_parts[..parent_parts.len()] == parent_parts[..]
}

fn ensure_non_symlink_dir(path: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing symbolic link directory {}", path.display()));
            }
            if !meta.is_dir() {
                return Err(format!("{} is not a directory", path.display()));
            }
            Ok(())
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(path).map_err(|create_err| format!("could not create {}: {create_err}", path.display()))?;
            let meta = std::fs::symlink_metadata(path).map_err(|stat_err| format!("could not verify {}: {stat_err}", path.display()))?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!("{} is not a plain directory", path.display()));
            }
            Ok(())
        }
        Err(err) => Err(format!("could not inspect {}: {err}", path.display())),
    }
}

pub(super) fn prepare_verified_plugin_dirs(base_dir: &Path, id: &str) -> Result<(PathBuf, PathBuf), String> {
    if !valid_id(id) {
        return Err(format!("refusing invalid restricted plugin id {id:?}"));
    }
    let canon_base = std::fs::canonicalize(base_dir).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize plugins directory {}: {err}", base_dir.display()))?;
    let case_insensitive = cfg!(any(windows, target_os = "macos"));

    let data_root = base_dir.join("data");
    ensure_non_symlink_dir(&data_root)?;
    let canon_data_root = std::fs::canonicalize(&data_root).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", data_root.display()))?;
    if !is_strictly_inside(&canon_data_root, &canon_base, case_insensitive) {
        return Err(format!("data root {} escapes {}", canon_data_root.display(), canon_base.display()));
    }

    let mut data_cursor = data_root.clone();
    for part in id.split('/') {
        data_cursor.push(part);
        ensure_non_symlink_dir(&data_cursor)?;
    }
    let canon_plugin_data = std::fs::canonicalize(&data_cursor).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", data_cursor.display()))?;
    if !is_strictly_inside(&canon_plugin_data, &canon_data_root, case_insensitive) {
        return Err(format!("plugin data directory {} escapes {}", canon_plugin_data.display(), canon_data_root.display()));
    }

    let packages_root = base_dir.join("packages");
    let pkg_meta = std::fs::symlink_metadata(&packages_root).map_err(|err| format!("could not inspect {}: {err}", packages_root.display()))?;
    if pkg_meta.file_type().is_symlink() || !pkg_meta.is_dir() {
        return Err(format!("packages root {} must be a plain directory", packages_root.display()));
    }
    let canon_packages_root = std::fs::canonicalize(&packages_root).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", packages_root.display()))?;
    if !is_strictly_inside(&canon_packages_root, &canon_base, case_insensitive) {
        return Err(format!("packages root {} escapes {}", canon_packages_root.display(), canon_base.display()));
    }

    let mut pkg_cursor = packages_root.clone();
    for part in id.split('/') {
        pkg_cursor.push(part);
        let meta = std::fs::symlink_metadata(&pkg_cursor).map_err(|err| format!("could not inspect package folder {}: {err}", pkg_cursor.display()))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(format!("plugin package folder {} must be a plain directory", pkg_cursor.display()));
        }
    }
    let canon_plugin_pkg = std::fs::canonicalize(&pkg_cursor).map(|p| plain_path(&p)).map_err(|err| format!("could not canonicalize {}: {err}", pkg_cursor.display()))?;
    if !is_strictly_inside(&canon_plugin_pkg, &canon_packages_root, case_insensitive) {
        return Err(format!("plugin package directory {} escapes {}", canon_plugin_pkg.display(), canon_packages_root.display()));
    }

    Ok((canon_plugin_pkg, canon_plugin_data))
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

pub(super) fn args_for_plugin(launch: &Launch, id: &str, locale: &str) -> Result<Vec<OsString>, String> {
    if !valid_id(id) {
        return Err(format!("refusing invalid restricted plugin id {id:?}"));
    }
    let raw_dir = plain_path(&launch.dir);
    if raw_dir.as_os_str().is_empty() || !raw_dir.is_absolute() {
        return Err(format!("refusing non-absolute plugins directory {:?}", launch.dir));
    }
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
    grant(&mut args, "allow-fs-read", &under(&raw_dir.join("packages"), id));
    let data = under(&raw_dir.join("data"), id);
    grant(&mut args, "allow-fs-read", &data);
    grant(&mut args, "allow-fs-write", &data);
    for ancestor in raw_dir.ancestors() {
        push_unique(&mut args, flag("allow-fs-read", &ancestor.join("package.json")));
    }
    if dir != raw_dir {
        for ancestor in dir.ancestors() {
            push_unique(&mut args, flag("allow-fs-read", &ancestor.join("package.json")));
        }
    }
    let script = canonical_variant(&launch.files.script).unwrap_or_else(|| plain_path(&launch.files.script));
    args.extend([
        script.into_os_string(),
        "--dir".into(),
        dir.into_os_string(),
        "--tier".into(),
        "restricted".into(),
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

fn require_settings_window(label: &str) -> Result<(), UserError> {
    if label == crate::settings_window::WINDOW_LABEL {
        Ok(())
    } else {
        Err(UserError::new("internal", "Only the settings window can change whether a plugin is trusted.").detail(format!("window={label}")))
    }
}

#[tauri::command]
pub(crate) async fn set_plugin_trusted(window: tauri::WebviewWindow, id: String, trusted: bool) -> Result<(), UserError> {
    require_settings_window(window.label())?;
    let dir = super::PLUGINS_DIR.get().ok_or_else(|| UserError::new("pluginsV3.trust", "The plugin host is not running, so Fuyu cannot change whether this plugin is trusted.").arg("id", id.as_str()))?;
    let file = dir.join(super::CONFIG);
    builtins::rewrite(&file, |detail| UserError::new("pluginsV3.trust", "Fuyu could not change whether this plugin is trusted.").arg("id", id.as_str()).detail(detail), |text| builtins_file::set_trusted(text, &id, trusted))
}

#[cfg(test)]
#[path = "restricted_tests.rs"]
mod tests;
