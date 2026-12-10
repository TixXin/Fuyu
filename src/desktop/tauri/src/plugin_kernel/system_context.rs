use std::{
    collections::BTreeSet,
    path::Path,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock, PoisonError,
    },
    time::{Duration, SystemTime},
};

use plugin_base::{host_service, ServeError};
use serde::Serialize;
use serde_json::{json, Value};
use tauri::AppHandle;

pub(crate) const EVENT: &str = "systemContext.changed";
pub(crate) const EVENTS: [&str; 7] = ["app", "idle", "lock", "sleep", "power", "network", "displays"];
const IDLE_AFTER_SECONDS: u32 = 60;
const TICK: Duration = Duration::from_secs(2);
const SLOW_EVERY: u32 = 5;
const WAKE_GAP: Duration = Duration::from_secs(15);

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ContextApp {
    name: String,
    id: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ContextIdle {
    idle: bool,
    seconds: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ContextPower {
    on_battery: Option<bool>,
    percent: Option<u8>,
    saver: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ContextNetwork {
    online: bool,
    kind: Option<String>,
    metered: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ContextPrimary {
    width: u32,
    height: u32,
    scale: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ContextDisplays {
    count: u32,
    primary: Option<ContextPrimary>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub(crate) struct ContextSnapshot {
    app: Option<ContextApp>,
    idle: ContextIdle,
    locked: Option<bool>,
    power: ContextPower,
    network: ContextNetwork,
    displays: ContextDisplays,
}

struct Watch {
    events: BTreeSet<String>,
    stop: Arc<AtomicBool>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

pub(super) fn app_from_path(path: &str) -> ContextApp {
    let file = Path::new(path).file_name().map(|name| name.to_string_lossy().into_owned());
    let name = Path::new(path).file_stem().map_or_else(|| path.to_owned(), |stem| stem.to_string_lossy().into_owned());
    ContextApp { name, id: file }
}

fn app_now() -> Option<ContextApp> {
    #[cfg(windows)]
    {
        let window = crate::win32::window::foreground_window();
        let process = crate::win32::process::window_process_id(window);
        crate::win32::process::image_path(process).map(|path| app_from_path(&path))
    }
    #[cfg(target_os = "macos")]
    {
        crate::macos::apps::frontmost_path().map(|path| app_from_path(&path))
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        None
    }
}

pub(super) fn idle_of(seconds: u32) -> ContextIdle {
    ContextIdle { idle: seconds >= IDLE_AFTER_SECONDS, seconds }
}

fn idle_now() -> ContextIdle {
    idle_of(crate::platform::session::idle_seconds().unwrap_or(0))
}

fn power_now() -> ContextPower {
    let saver = Some(crate::platform::power::is_low_power_mode());
    crate::platform::power::power_source().map_or(
        ContextPower { on_battery: None, percent: None, saver },
        |source| ContextPower { on_battery: Some(!source.plugged_in), percent: source.battery, saver },
    )
}

fn network_now() -> ContextNetwork {
    crate::platform::network_status::status().map_or(ContextNetwork { online: false, kind: None, metered: None }, |(online, kind, metered)| ContextNetwork { online, kind, metered })
}

fn displays_now() -> ContextDisplays {
    let Some(app) = APP.get() else { return ContextDisplays { count: 0, primary: None } };
    let count = app.available_monitors().map_or(0, |monitors| u32::try_from(monitors.len()).unwrap_or(u32::MAX));
    let primary = app.primary_monitor().ok().flatten().map(|monitor| ContextPrimary { width: monitor.size().width, height: monitor.size().height, scale: monitor.scale_factor() });
    ContextDisplays { count, primary }
}

fn snapshot() -> ContextSnapshot {
    ContextSnapshot { app: app_now(), idle: idle_now(), locked: Some(crate::platform::session::is_locked()), power: power_now(), network: network_now(), displays: displays_now() }
}

fn emit(kind: &str, data: Value) {
    super::emit_to_host(EVENT, json!({ "kind": kind, "data": data }));
}

#[derive(Default)]
struct Seen {
    app: Option<ContextApp>,
    idle: Option<bool>,
    locked: Option<bool>,
    power: Option<ContextPower>,
    network: Option<ContextNetwork>,
    displays: Option<ContextDisplays>,
}

pub(super) fn changed<T: PartialEq + Clone>(seen: &mut Option<T>, now: T) -> Option<T> {
    let first = seen.is_none();
    if seen.as_ref() == Some(&now) {
        return None;
    }
    *seen = Some(now.clone());
    (!first).then_some(now)
}

fn tick(events: &BTreeSet<String>, seen: &mut Seen, count: u32) {
    let wants = |kind: &str| events.contains(kind);
    if wants("app") {
        if let Some(app) = app_now().and_then(|app| changed(&mut seen.app, app)) {
            emit("app", json!(app));
        }
    }
    if wants("idle") {
        let idle = idle_now();
        if changed(&mut seen.idle, idle.idle).is_some() {
            emit("idle", json!(idle));
        }
    }
    if wants("lock") {
        if let Some(locked) = changed(&mut seen.locked, crate::platform::session::is_locked()) {
            emit("lock", json!({ "locked": locked }));
        }
    }
    if wants("power") {
        if let Some(power) = changed(&mut seen.power, power_now()) {
            emit("power", json!(power));
        }
    }
    if count.is_multiple_of(SLOW_EVERY) && wants("network") {
        if let Some(network) = changed(&mut seen.network, network_now()) {
            emit("network", json!(network));
        }
    }
    if count.is_multiple_of(SLOW_EVERY) && wants("displays") {
        if let Some(displays) = changed(&mut seen.displays, displays_now()) {
            emit("displays", json!(displays));
        }
    }
}

pub(super) fn woke(before: SystemTime, after: SystemTime) -> bool {
    after.duration_since(before).is_ok_and(|gap| gap > TICK + WAKE_GAP)
}

pub(super) fn slept(before: SystemTime, after: SystemTime) -> Option<Value> {
    if !woke(before, after) {
        return None;
    }
    let since = before.duration_since(SystemTime::UNIX_EPOCH).ok().map(|gap| gap.as_millis() as u64);
    Some(json!({ "asleep": false, "since": since }))
}

fn run(events: &BTreeSet<String>, stop: &AtomicBool) {
    let mut seen = Seen::default();
    let mut count = 0_u32;
    let mut last = SystemTime::now();
    while !stop.load(Ordering::Relaxed) {
        let now = SystemTime::now();
        if let Some(event) = slept(last, now).filter(|_| events.contains("sleep")) {
            emit("sleep", event);
        }
        last = now;
        tick(events, &mut seen, count);
        count = count.wrapping_add(1);
        std::thread::sleep(TICK);
    }
}

pub(super) fn wanted(events: Vec<String>) -> BTreeSet<String> {
    events.into_iter().filter(|event| EVENTS.contains(&event.as_str())).collect()
}

fn watch(events: BTreeSet<String>) -> Result<(), String> {
    let mut slot = WATCH.lock().unwrap_or_else(PoisonError::into_inner);
    if slot.as_ref().is_some_and(|current| current.events == events) {
        return Ok(());
    }
    if let Some(old) = slot.take() {
        old.stop.store(true, Ordering::Relaxed);
    }
    if events.is_empty() {
        return Ok(());
    }
    let stop = Arc::new(AtomicBool::new(false));
    let (running, watched) = (stop.clone(), events.clone());
    std::thread::Builder::new()
        .name("system-context".into())
        .spawn(move || run(&watched, &running))
        .map_err(|error| format!("could not start the system context watcher: {error}"))?;
    *slot = Some(Watch { events, stop });
    Ok(())
}

pub(super) fn stop() {
    let _ = watch(BTreeSet::new());
}

#[host_service("systemContext.snapshot")]
fn snapshot_for_host() -> Result<ContextSnapshot, ServeError> {
    Ok(snapshot())
}

#[host_service("systemContext.watch")]
fn watch_for_host(events: Vec<String>) -> Result<Vec<String>, ServeError> {
    let events = wanted(events);
    watch(events.clone()).map_err(|error| ServeError::new("failed", error))?;
    Ok(events.into_iter().collect())
}

#[cfg(test)]
#[path = "system_context_tests.rs"]
mod tests;
