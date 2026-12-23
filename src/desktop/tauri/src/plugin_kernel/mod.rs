pub(crate) mod accounts;
pub(crate) mod action_link;
mod activities;
mod biometrics;
mod bisect;
mod capture_service;
mod computer_control;
mod drag_service;
mod input_control;
mod ocr_service;
pub(crate) mod builtins;
mod builtins_file;
mod containment;
pub(crate) mod desktop_widgets_grants;
#[cfg(debug_assertions)]
pub(crate) mod diagnostics;
pub(crate) mod host_service_call;
pub(crate) mod keybindings;
pub(crate) mod macos_widgets;
pub(crate) mod market_link;
mod methods;
pub(crate) mod mobile_new_session;
pub(crate) mod mobile_surface;
pub(crate) mod mobile_surface_grants;
pub(crate) mod node_import;
mod node_status;
pub(crate) mod notice_services;
pub(crate) mod notifications;
#[cfg(windows)]
mod notifications_toast;
pub(crate) mod package_open;
mod plugin_id_list;
pub(crate) mod plugin_link;
pub(crate) mod plugin_windows;
mod plugin_windows_driver;
pub(crate) mod pointer_grants;
pub(crate) mod pointer_monitor;
pub(crate) mod protocol;
pub(crate) mod restricted;
mod safe_mode;
#[cfg(windows)]
mod session_end;
pub(crate) mod secrets;
pub(crate) mod selection;
pub(crate) mod selection_grants;
pub(crate) mod sound_service;
pub(crate) mod system_control;
pub(crate) mod system_control_grants;
mod system_control_power;
mod system_context;
mod tray_cards;
mod v2_builtins;
pub(crate) mod v2_migration;
pub(crate) mod view_ir;
pub(crate) mod window_ipc;
mod windows_manage;
pub(crate) mod windows_manage_layout;
pub(crate) mod worker;

use std::{
    path::PathBuf,
    sync::{Arc, Mutex, OnceLock},
    time::Duration,
};

use fuyu_kernel::plugin_kernel::{
    host_log, isolated_pool,
    main_host::{self, PoolLaunch},
    restricted::{HostFiles, Launch, CONFIG},
    restricted_pool,
};
pub(crate) use fuyu_kernel::plugin_kernel::main_host::ready_host;
use main_host::{current_locale, describe, ready_generation, supervisor, wait_for_supervisor};
use plugin_base::{node_for_host, official_download, ChosenNode, Event, HostSpec, HostState, NodeSearch, NodeSource, Progress, Supervisor, Timing, MINIMUM_NODE};
use serde::Serialize;
use tauri::AppHandle;

const SWITCH: &str = "FUYU_PLUGINS_V3";
const RELEASE_ORIGINS: [&str; 3] = ["tauri://localhost", "http://tauri.localhost", "https://tauri.localhost"];

static APP: OnceLock<AppHandle> = OnceLock::new();
static PLUGINS_DIR: OnceLock<PathBuf> = OnceLock::new();
static HOST_START: OnceLock<HostStart> = OnceLock::new();
static TRACKER: OnceLock<Mutex<safe_mode::Tracker>> = OnceLock::new();

fn on_by_default(_development: bool, _version: &str) -> bool {
    true
}

fn enabled(default_on: bool, switch: Option<&str>) -> bool {
    if default_on {
        switch != Some("0")
    } else {
        switch == Some("1")
    }
}

fn switched_on() -> bool {
    enabled(on_by_default(cfg!(debug_assertions), env!("CARGO_PKG_VERSION")), std::env::var(SWITCH).ok().as_deref())
}

fn host_script() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../packages/plugin-base/src/host/main.mjs")
}

fn builtins_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/features")
}

const BUNDLED_HOST: &str = "plugins-v3/host/main.mjs";
const BUNDLED_BUILTINS: &str = "plugins-v3/builtins";

fn host_files(resources: Option<&std::path::Path>, development: bool) -> HostFiles {
    match resources.filter(|_| !development) {
        Some(dir) if dir.join(BUNDLED_HOST).is_file() => {
            let dir = without_verbatim_prefix(dir);
            HostFiles { script: dir.join(BUNDLED_HOST), builtins: dir.join(BUNDLED_BUILTINS), bundled: true }
        }
        _ => HostFiles { script: host_script(), builtins: builtins_dir(), bundled: false },
    }
}

fn without_verbatim_prefix(path: &std::path::Path) -> PathBuf {
    match path.to_str().and_then(|text| text.strip_prefix(r"\\?\")) {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

fn window_origins(dev_url: Option<&str>) -> Vec<String> {
    let mut origins: Vec<String> = RELEASE_ORIGINS.iter().map(|origin| (*origin).to_owned()).collect();
    if let Some(url) = dev_url.and_then(|url| url.split_once("://").map(|(scheme, rest)| format!("{scheme}://{}", rest.split('/').next().unwrap_or(rest)))) {
        origins.push(url);
    }
    origins
}

fn host_origins(development: bool, dev_url: Option<&str>) -> Vec<String> {
    window_origins(dev_url.filter(|_| development))
}

const SAFE_SWITCH: &str = "FUYU_PLUGINS_V3_SAFE";
const INSPECT_SWITCH: &str = "FUYU_PLUGIN_INSPECT";
const MAX_OLD_SPACE_SWITCH: &str = "FUYU_PLUGIN_HOST_MAX_OLD_SPACE_MB";
const MAX_SEMI_SPACE_MB: u32 = 2;
const DEFAULT_MAX_OLD_SPACE_MB: u32 = 192;
const MIN_MAX_OLD_SPACE_MB: u32 = 64;
const MAX_MAX_OLD_SPACE_MB: u32 = 2048;

fn resolve_max_old_space_mb(raw: Option<&str>) -> u32 {
    raw.and_then(|value| value.trim().parse::<u32>().ok())
        .map(|mb| mb.clamp(MIN_MAX_OLD_SPACE_MB, MAX_MAX_OLD_SPACE_MB))
        .unwrap_or(DEFAULT_MAX_OLD_SPACE_MB)
}

fn inspect_enabled(development: bool, switch: Option<&str>, dir: &std::path::Path) -> bool {
    if development || switch == Some("1") {
        return true;
    }
    std::fs::read_to_string(dir.join(CONFIG)).is_ok_and(|text| builtins_file::has_dev_plugins(&text))
}

#[derive(Debug, Clone, Default, PartialEq)]
struct HostMode {
    development: bool,
    safe: Option<String>,
    bisect: Vec<String>,
    max_old_space_mb: Option<u32>,
    locale: Option<String>,
    audit: bool,
    inspect: bool,
    disable_sigusr1: bool,
}

fn host_args(dir: PathBuf, files: &HostFiles, origins: &[String], mode: &HostMode) -> Vec<std::ffi::OsString> {
    let old_space_mb = mode.max_old_space_mb.unwrap_or(DEFAULT_MAX_OLD_SPACE_MB).clamp(MIN_MAX_OLD_SPACE_MB, MAX_MAX_OLD_SPACE_MB);
    let mut args: Vec<std::ffi::OsString> = vec![
        "--disallow-code-generation-from-strings".into(),
        format!("--max-semi-space-size={MAX_SEMI_SPACE_MB}").into(),
        format!("--max-old-space-size={old_space_mb}").into(),
    ];
    if mode.disable_sigusr1 {
        args.push("--disable-sigusr1".into());
    }
    if files.bundled && !mode.development {
        args.push("--no-experimental-strip-types".into());
    }
    if mode.development {
        args.push("--expose-internals".into());
        args.push("--enable-source-maps".into());
    }
    if mode.audit {
        args.push("--permission-audit".into());
        if mode.inspect {
            args.push("--allow-inspector".into());
        }
    }
    args.extend([
        files.script.clone().into(),
        "--dir".into(),
        dir.into(),
        "--builtins".into(),
        files.builtins.clone().into(),
        "--app-version".into(),
        env!("CARGO_PKG_VERSION").into(),
        "--watch".into(),
    ]);
    args.push("--tier".into());
    args.push("main".into());
    if let Some(locale) = &mode.locale {
        args.push("--locale".into());
        args.push(locale.into());
    }
    if mode.development {
        args.push("--dev".into());
    }
    if let Some(safe) = &mode.safe {
        args.push("--safe".into());
        args.push(safe.into());
    }
    for id in &mode.bisect {
        args.push(format!("--bisect={id}").into());
    }
    for origin in origins {
        args.push("--origin".into());
        args.push(origin.into());
    }
    args
}

const THREADPOOL: &str = "UV_THREADPOOL_SIZE";
const WINDOWS_THREADPOOL_SIZE: &str = "2";

fn host_env(windows: bool, inherited: Option<&str>) -> Vec<(std::ffi::OsString, std::ffi::OsString)> {
    if windows && inherited.is_none() {
        vec![(THREADPOOL.into(), WINDOWS_THREADPOOL_SIZE.into())]
    } else {
        Vec::new()
    }
}

fn plugins_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let dir = crate::home_dir::fuyu_home(tauri::Manager::path(app)).map_err(|error| error.to_string())?.join("plugins-v3");
    std::fs::create_dir_all(&dir).map_err(|error| format!("could not create {}: {error}", dir.display()))?;
    let config = dir.join(CONFIG);
    if !config.exists() {
        std::fs::write(&config, "[]\n").map_err(|error| format!("could not create {}: {error}", config.display()))?;
    }
    Ok(dir)
}

fn report(event: Event) {
    match event {
        Event::State(state) => eprintln!("[plugins-v3] host {}", describe(&state)),
        Event::Stderr(line) => eprintln!("[plugins-v3 host] {line}"),
        Event::Notification { method, params } => eprintln!("[plugins-v3 host {method}] {params}"),
    }
}

fn progress_reporter() -> impl FnMut(Progress) {
    let mut last: Option<(String, u64)> = None;
    move |progress: Progress| {
        node_status::gate().set(node_status::NodeStatus::Downloading {
            downloaded: progress.downloaded,
            total: progress.total,
            source: node_status::source_host(progress.url),
        });
        let step = progress.total.map(|total| (progress.downloaded * 10 / total.max(1)).min(10)).unwrap_or(progress.downloaded >> 24);
        if last.as_ref().is_some_and(|(url, seen)| url == progress.url && *seen == step) {
            return;
        }
        last = Some((progress.url.to_owned(), step));
        match progress.total {
            Some(total) => eprintln!("[plugins-v3] downloading Node from {}: {} of {} MB", progress.url, progress.downloaded >> 20, total >> 20),
            None => eprintln!("[plugins-v3] downloading Node from {}: {} MB", progress.url, progress.downloaded >> 20),
        }
    }
}

fn choose_node(data_dir: &std::path::Path) -> Result<ChosenNode, plugin_base::NodeFailure> {
    node_status::gate().set(node_status::NodeStatus::Checking);
    let download = official_download(crate::system::updater::get_updater_proxy());
    let chosen = node_for_host(&NodeSearch::from_env(), MINIMUM_NODE, data_dir, download, &mut progress_reporter())?;
    let source = match chosen.source {
        NodeSource::System => "found on this computer",
        NodeSource::Downloaded => "downloaded by Fuyu",
    };
    eprintln!("[plugins-v3] using Node {} ({source}) at {}", chosen.version, chosen.path.display());
    node_status::gate().set(node_status::NodeStatus::Ready);
    Ok(chosen)
}

fn tracker() -> Option<std::sync::MutexGuard<'static, safe_mode::Tracker>> {
    TRACKER.get()?.lock().ok()
}

fn spec_for(node: PathBuf, version: plugin_base::NodeVersion, dir: PathBuf, files: HostFiles, origins: Vec<String>, development: bool) -> impl FnMut(u32) -> HostSpec + Send + 'static {
    let env = host_env(cfg!(windows), std::env::var(THREADPOOL).ok().as_deref());
    let audit = version.has_permission_audit();
    let disable_sigusr1 = version.has_disable_sigusr1();
    move |generation| {
        let safe = tracker().and_then(|mut tracker| tracker.starting(generation));
        if let Some(safe) = &safe {
            eprintln!("[plugins-v3] safe mode: {} ({:?}, {} failed starts)", safe.mode, safe.cause, safe.failures);
        }
        let off = bisect::off(&dir);
        if !off.is_empty() {
            eprintln!("[plugins-v3] bisect: switching off {}", off.join(", "));
        }
        let mode = HostMode {
            development,
            safe: safe.map(|safe| safe.mode),
            bisect: off,
            max_old_space_mb: Some(resolve_max_old_space_mb(std::env::var(MAX_OLD_SPACE_SWITCH).ok().as_deref())),
            locale: Some(current_locale()),
            audit,
            inspect: inspect_enabled(development, std::env::var(INSPECT_SWITCH).ok().as_deref(), &dir),
            disable_sigusr1,
        };
        HostSpec { program: node.clone(), args: host_args(dir.clone(), &files, &origins, &mode), env: env.clone(), current_dir: None }
    }
}

fn track(event: &Event) {
    match event {
        Event::State(HostState::Down { generation, reason, .. }) => {
            if let Some(mut tracker) = tracker() {
                tracker.went_down(*generation, reason);
            }
            crate::timer::background::timers().service.plugin_host_down();
        }
        Event::State(HostState::Ready { generation, .. }) => {
            let generation = *generation;
            crate::timer::background::timers().service.plugin_host_ready();
            crate::startup_trace::mark("plugin_host.ready", Some(format!("gen={generation}")));
            crate::startup_trace::flush();
            let _ = std::thread::Builder::new().name("plugin-host-bisect".into()).spawn(move || resend_bisect(generation));
            let _ = std::thread::Builder::new().name("plugin-host-proxy".into()).spawn(move || resend_proxy(generation));
            let _ = std::thread::Builder::new().name("plugin-host-locale".into()).spawn(move || resend_locale(generation));
            let _ = std::thread::Builder::new().name("plugin-host-power".into()).spawn(move || resend_power(generation));
            if let Some(app) = APP.get() {
                crate::tray_menu::commands::sync_from_host(app);
            }
            let _ = std::thread::Builder::new().name("plugin-host-healthy".into()).spawn(move || {
                std::thread::sleep(safe_mode::HEALTHY_AFTER);
                if let Some(mut tracker) = tracker() {
                    tracker.healthy(generation);
                }
                retry_without_safe_mode(generation);
            });
        }
        _ => {}
    }
}

fn retry_without_safe_mode(generation: u32) {
    let Some(wait) = tracker().and_then(|tracker| tracker.retry_after(generation)) else { return };
    std::thread::sleep(wait.saturating_sub(safe_mode::HEALTHY_AFTER));
    if !tracker().is_some_and(|mut tracker| tracker.retry(generation)) {
        return;
    }
    eprintln!("[plugins-v3] safe mode ran well for {} min; starting every plugin again", wait.as_secs() / 60);
    if let Some(supervisor) = supervisor() {
        supervisor.restart();
    }
}

const BISECT_TIMEOUT: Duration = Duration::from_secs(5);
const HOTKEY_TIMEOUT: Duration = Duration::from_secs(5);
const WINDOW_EVENT_TIMEOUT: Duration = Duration::from_secs(3);

pub(crate) fn notify_hotkey(plugin_id: &str, command: &str, args: Option<serde_json::Value>) {
    let Some(supervisor) = supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) else {
        return;
    };
    let mut params = serde_json::json!({ "pluginId": plugin_id, "command": command });
    if let Some(args) = args {
        params["args"] = args;
    }
    if let Err(error) = supervisor.call("hotkey", params, HOTKEY_TIMEOUT) {
        eprintln!("[plugins-v3] could not deliver hotkey {plugin_id}:{command}: {error}");
    }
}

pub(crate) fn notify_window_event(payload: serde_json::Value) {
    let Some(supervisor) = supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) else {
        return;
    };
    if let Err(error) = supervisor.call("windowEvent", payload, WINDOW_EVENT_TIMEOUT) {
        eprintln!("[plugins-v3] could not deliver plugin window event: {error}");
    }
}

pub(crate) fn emit_to_host(name: &str, data: serde_json::Value) {
    let Some(supervisor) = supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) else {
        return;
    };
    let _ = supervisor.emit(name, data);
}

fn cleanup_host_resources() {
    keybindings::clear();
    fuyu_kernel::local_api::activities::clear_plugin(None);
    tray_cards::clear_all();
    system_control::on_host_disconnected();
    pointer_monitor::on_host_disconnected();
    crate::clipboard_history::host::on_host_disconnected();
}

fn close_plugin_windows() {
    if let Some(app) = APP.get() {
        plugin_windows::close_all(app);
    } else {
        plugin_windows::clear();
    }
}

fn settle_plugin_windows(event: &Event) {
    match event {
        Event::State(HostState::Starting { .. } | HostState::Down { .. }) if !main_host::stopping() => plugin_windows::park_all(),
        Event::State(HostState::Ready { ready, .. }) => plugin_windows::host_ready(&ready["plugins"]),
        Event::State(_) => close_plugin_windows(),
        _ => {}
    }
}

fn resend_bisect(generation: u32) {
    let Some(dir) = PLUGINS_DIR.get() else { return };
    let Some(supervisor) = wait_for_supervisor() else { return };
    if ready_generation(&supervisor) != Some(generation) {
        return;
    }
    if let Err(error) = supervisor.call(bisect::METHOD, bisect::params(&bisect::off(dir)), BISECT_TIMEOUT) {
        eprintln!("[plugins-v3] could not hand the bisect list to the plugin host (#{generation}): {error}");
    }
}

fn send_proxy(supervisor: &Supervisor) {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Err(error) = supervisor.call("proxy", crate::system::proxy::host_payload(), BISECT_TIMEOUT) {
        eprintln!("[plugins-v3] could not hand the proxy setting to the plugin host: {error}");
    }
}

fn resend_proxy(generation: u32) {
    let Some(supervisor) = wait_for_supervisor() else { return };
    if ready_generation(&supervisor) == Some(generation) {
        send_proxy(&supervisor);
    }
}

pub(crate) fn notify_proxy_changed() {
    let _ = std::thread::Builder::new().name("plugin-host-proxy-update".into()).spawn(move || {
        if let Some(supervisor) = supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) {
            send_proxy(&supervisor);
        }
    });
}

fn resend_locale(generation: u32) {
    let Some(supervisor) = wait_for_supervisor() else { return };
    if ready_generation(&supervisor) != Some(generation) {
        return;
    }
    let payload = serde_json::json!({ "locale": current_locale() });
    if let Err(error) = supervisor.call("locale", payload, BISECT_TIMEOUT) {
        eprintln!("[plugins-v3] could not hand the locale setting to the plugin host (#{generation}): {error}");
    }
}

pub(crate) fn notify_locale_changed() {
    let _ = std::thread::Builder::new().name("plugin-host-locale-update".into()).spawn(move || {
        let Some(supervisor) = supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) else {
            return;
        };
        let payload = serde_json::json!({ "locale": current_locale() });
        if let Err(error) = supervisor.call("locale", payload, BISECT_TIMEOUT) {
            eprintln!("[plugins-v3] could not update locale setting in the plugin host: {error}");
        }
    });
}

fn resend_power(generation: u32) {
    let Some(supervisor) = wait_for_supervisor() else { return };
    if ready_generation(&supervisor) != Some(generation) {
        return;
    }
    let payload = crate::system::power_mode::host_payload();
    if let Err(error) = supervisor.call("power", payload, BISECT_TIMEOUT) {
        eprintln!("[plugins-v3] could not hand the power policy to the plugin host (#{generation}): {error}");
    }
}

pub(crate) fn notify_power_changed() {
    let payload = crate::system::power_mode::host_payload();
    let _ = std::thread::Builder::new().name("plugin-host-power-update".into()).spawn(move || {
        if let Some(supervisor) = supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) {
            if let Err(error) = supervisor.call("power", payload.clone(), BISECT_TIMEOUT) {
                eprintln!("[plugins-v3] could not update power policy in the plugin host: {error}");
            }
        }
        restricted_pool::notify_power(payload.clone());
        isolated_pool::notify_power(payload);
    });
}

fn send_bisect(params: serde_json::Value) -> Result<Option<serde_json::Value>, plugin_base::RpcError> {
    match supervisor().filter(|supervisor| ready_generation(supervisor).is_some()) {
        Some(supervisor) => supervisor.call(bisect::METHOD, params, BISECT_TIMEOUT).map(Some),
        None => Ok(None),
    }
}

#[expect(dead_code, reason = "E36.5.9 reads the bisect for its plugin page")]
pub(crate) fn plugin_bisect() -> Option<bisect::Bisect> {
    bisect::read(PLUGINS_DIR.get()?)
}

#[expect(dead_code, reason = "E36.5.9 calls it from its bisect commands")]
pub(crate) fn set_plugin_bisect(next: Option<&bisect::Bisect>) -> Result<bisect::Applied, String> {
    let dir = PLUGINS_DIR.get().ok_or("the plugin kernel is not running")?;
    bisect::apply(dir, next, send_bisect)
}

#[derive(Clone)]
struct HostStart {
    home: PathBuf,
    dir: PathBuf,
    files: HostFiles,
    origins: Vec<String>,
    development: bool,
    serve: Arc<plugin_base::Serve>,
}

fn start_in_background() -> Result<(), String> {
    std::thread::Builder::new()
        .name("plugin-host-start".into())
        .spawn(|| {
            if let Err(error) = start() {
                eprintln!("[plugins-v3] the plugin host did not start: {error}");
            }
        })
        .map(|_| ())
        .map_err(|error| format!("could not start the plugin host thread: {error}"))
}

fn start() -> Result<(), String> {
    static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
    let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if main_host::stopping() || supervisor().is_some() {
        return Ok(());
    }
    let Some(HostStart { home, dir, files, origins, development, serve }) = HOST_START.get().cloned() else { return Ok(()) };
    let node = loop {
        match choose_node(&home) {
            Ok(node) => break node,
            Err(error) => {
                eprintln!("[plugins-v3] no Node for the plugin host: {error}");
                node_status::gate().set(error.into());
                if !node_status::gate().wait_for_retry() {
                    return Ok(());
                }
            }
        }
    };
    let launch = Launch { node: node.path.clone(), version: node.version, dir: dir.clone(), files: files.clone(), env: host_env(cfg!(windows), std::env::var(THREADPOOL).ok().as_deref()) };
    main_host::configure_pools(PoolLaunch { launch, app_version: env!("CARGO_PKG_VERSION"), dev_root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..") });
    let log_home = home.clone();
    let supervisor = Supervisor::start_serving(spec_for(node.path, node.version, dir, files, origins, development), containment::shared(), Timing::default(), Some(serve), move |event| {
        protocol::observe(&event);
        restricted_pool::observe(&event);
        isolated_pool::observe(&event);
        if matches!(event, Event::State(HostState::Starting { .. } | HostState::Down { .. } | HostState::Stopped)) {
            cleanup_host_resources();
            system_context::stop();
        }
        settle_plugin_windows(&event);
        host_log::observe(&log_home, env!("CARGO_PKG_VERSION"), &event);
        track(&event);
        report(event);
    })?;
    main_host::install(supervisor)
}

pub(crate) fn init(app: &AppHandle) -> Result<(), String> {
    let _ = APP.set(app.clone());
    keybindings::init(app);
    plugin_windows::init(app);
    system_context::init(app);
    system_control::init(app);
    windows_manage::init(app);
    pointer_monitor::init(app);
    selection::init(app);
    notifications::init(app);
    plugin_link::init(app);
    #[cfg(target_os = "macos")]
    macos_widgets::init(app);
    mobile_new_session::init(app);
    mobile_surface::init(app);
    accounts::init(app);
    if !switched_on() {
        return Ok(());
    }
    if !cfg!(debug_assertions) {
        eprintln!("[plugins-v3] release build {}: starting the plugin host", env!("CARGO_PKG_VERSION"));
    }
    let _ = node_status::gate();
    let home = crate::home_dir::fuyu_home(tauri::Manager::path(app)).map_err(|error| error.to_string())?;
    let dir = plugins_dir(app)?;
    let _ = PLUGINS_DIR.set(dir.clone());
    let _ = main_host::gate();
    let dev_url = app.config().build.dev_url.as_ref().map(ToString::to_string);
    let origins = host_origins(cfg!(debug_assertions), dev_url.as_deref());
    let files = host_files(tauri::Manager::path(app).resource_dir().ok().as_deref(), cfg!(debug_assertions));
    eprintln!("[plugins-v3] host script {}", files.script.display());
    let shift = crate::platform::input::is_shift_key_down();
    let serve = methods::table(app)?;
    let _ = TRACKER.set(Mutex::new(safe_mode::Tracker::new(Some(&dir), std::env::var(SAFE_SWITCH).ok(), shift)));
    let _ = HOST_START.set(HostStart { home, dir, files, origins, development: cfg!(debug_assertions), serve: Arc::new(serve) });
    #[cfg(windows)]
    if let Err(error) = crate::win32::session_end::watch(session_end::changed) {
        eprintln!("[plugins-v3] could not watch for the session ending: {error}");
    }
    start_in_background()
}

#[derive(Debug, Clone, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostConnection {
    enabled: bool,
    port: Option<u64>,
    token: Option<String>,
    generation: Option<u32>,
    safe_mode: Option<safe_mode::SafeMode>,
    node: Option<node_status::NodeStatus>,
}

fn connection_from(enabled: bool, state: Option<&HostState>) -> HostConnection {
    match state {
        None => HostConnection { enabled, ..HostConnection::default() },
        Some(HostState::Ready { generation, ready, .. }) => HostConnection {
            enabled: true,
            port: ready["windows"]["port"].as_u64(),
            token: ready["windows"]["token"].as_str().map(str::to_owned),
            generation: Some(*generation),
            safe_mode: None,
            node: None,
        },
        Some(_) => HostConnection { enabled: true, ..HostConnection::default() },
    }
}

fn connection_now(switched_on: bool, slot: Option<&Mutex<Option<Arc<Supervisor>>>>) -> HostConnection {
    let Some(slot) = slot else { return connection_from(switched_on, None) };
    let state = slot.lock().ok().and_then(|supervisor| supervisor.as_ref().map(|supervisor| supervisor.state()));
    connection_from(true, state.as_ref())
}

#[tauri::command]
pub(crate) async fn get_plugin_host_connection(window: tauri::WebviewWindow) -> HostConnection {
    let connection = connection_now(switched_on(), main_host::slot());
    window_ipc::window_connection(window.label().to_owned(), connection, supervisor(), window_ipc::plugin_window).await
}

#[tauri::command]
pub(crate) fn retry_plugin_host_node() -> bool {
    node_status::gate().retry()
}

#[tauri::command]
pub(crate) fn exit_plugin_safe_mode() -> Result<bool, String> {
    let left = tracker().is_some_and(|mut tracker| tracker.leave());
    if left {
        if let Some(supervisor) = supervisor() {
            supervisor.restart();
        }
    }
    Ok(left)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct HostMemory {
    pid: u32,
    bytes: u64,
    measure: &'static str,
}

const MEMORY_MEASURE: &str = if cfg!(windows) { "private-working-set" } else { "phys-footprint" };

fn host_pid(slot: Option<&Mutex<Option<Arc<Supervisor>>>>) -> Option<u32> {
    match slot?.lock().ok()?.as_ref()?.state() {
        HostState::Ready { pid, .. } => Some(pid),
        _ => None,
    }
}

fn memory_of(pid: Option<u32>, read: impl Fn(u32) -> Option<u64>) -> Option<HostMemory> {
    let pid = pid?;
    read(pid).map(|bytes| HostMemory { pid, bytes, measure: MEMORY_MEASURE })
}

#[tauri::command]
pub(crate) fn get_plugin_host_memory() -> Option<HostMemory> {
    memory_of(host_pid(main_host::slot()), crate::platform::private_memory::private_bytes)
}

#[tauri::command]
pub(crate) async fn open_plugins_folder(app: AppHandle) -> Result<(), crate::user_error::UserError> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = plugins_dir(&app)?;
        tauri_plugin_opener::open_path(&dir, None::<&str>)
            .map_err(|error| crate::user_error::UserError::new("pluginsV3.openFolder", "Could not open the plugins folder.").detail(error))
    })
    .await
    .map_err(|error| crate::user_error::UserError::new("internal", "Something went wrong inside the island.").detail(error))?
}

pub(crate) fn respond(request: &tauri::http::Request<Vec<u8>>) -> tauri::http::Response<Vec<u8>> {
    protocol::respond(PLUGINS_DIR.get().map(PathBuf::as_path), request)
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::plugin_kernel::get_plugin_host_connection,
            crate::plugin_kernel::get_plugin_host_memory,
            crate::plugin_kernel::open_plugins_folder,
            crate::plugin_kernel::exit_plugin_safe_mode,
            crate::plugin_kernel::retry_plugin_host_node,
            crate::plugin_kernel::node_import::get_plugin_host_node_archive,
            crate::plugin_kernel::node_import::import_plugin_host_node,
            crate::plugin_kernel::builtins::get_builtin_plugins,
            crate::plugin_kernel::builtins::set_builtin_plugin_enabled,
            crate::plugin_kernel::restricted::set_plugin_trusted,
            crate::plugin_kernel::builtins::set_builtin_plugin_config,
            crate::plugin_kernel::v2_migration::get_v2_plugin_migration,
            crate::plugin_kernel::v2_migration::dismiss_v2_plugin_migration,
            crate::plugin_kernel::package_open::take_pending_plugin_package,
            crate::plugin_kernel::package_open::take_pending_plugin_packages,
            crate::plugin_kernel::package_open::read_plugin_package_files,
            crate::plugin_kernel::market_link::take_pending_market_install,
            crate::plugin_kernel::action_link::take_pending_action_import,
            crate::plugin_kernel::action_link::save_action_file,
            crate::plugin_kernel::system_control::get_plugin_system_grants,
            crate::plugin_kernel::system_control::set_plugin_system_grant,
            crate::plugin_kernel::system_control::revoke_plugin_system_grants,
            crate::plugin_kernel::system_control::get_plugin_system_audit,
            crate::plugin_kernel::plugin_windows::close_widget_plugin_windows,
            crate::plugin_kernel::window_ipc::close_plugin_window,
            crate::plugin_kernel::window_ipc::set_plugin_window_waiting,
            crate::plugin_kernel::pointer_monitor::get_plugin_pointer_grants,
            crate::plugin_kernel::pointer_monitor::set_plugin_pointer_grant,
            crate::plugin_kernel::pointer_monitor::revoke_plugin_pointer_grants,
            crate::plugin_kernel::pointer_monitor::get_plugin_pointer_audit,
            crate::plugin_kernel::pointer_monitor::get_active_pointer_watchers,
            crate::plugin_kernel::selection::get_plugin_selection_grants,
            crate::plugin_kernel::selection::set_plugin_selection_grant,
            crate::plugin_kernel::selection::revoke_plugin_selection_grants,
            crate::plugin_kernel::selection::get_plugin_selection_audit,
            crate::plugin_kernel::mobile_new_session::get_mobile_new_session_grant,
            crate::plugin_kernel::mobile_new_session::set_mobile_new_session_grant,
            crate::plugin_kernel::mobile_new_session::clear_mobile_new_session_log,
            crate::plugin_kernel::mobile_new_session::stop_mobile_new_sessions,
            crate::plugin_kernel::mobile_surface::get_mobile_surface_grants,
            crate::plugin_kernel::mobile_surface::set_mobile_surface_grant,
            crate::plugin_kernel::mobile_surface::revoke_mobile_surface_grants,
            crate::plugin_kernel::mobile_surface::get_mobile_surface_audit,
            crate::plugin_kernel::notifications::get_plugin_notification_mutes,
            crate::plugin_kernel::notifications::set_plugin_notifications_enabled,
            crate::plugin_kernel::plugin_link::get_plugin_link_approvals,
            crate::plugin_kernel::plugin_link::revoke_plugin_link_approval,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

pub(crate) fn shutdown() {
    main_host::stop_for_good();
    stop_host();
}

fn stop_host() {
    node_status::gate().stop();
    main_host::wake_waiting();
    restricted_pool::stop();
    isolated_pool::stop();
    let supervisor = main_host::take();
    if let Some(supervisor) = supervisor {
        supervisor.stop();
    }
    cleanup_host_resources();
    close_plugin_windows();
}

#[cfg(test)]
mod tests;
