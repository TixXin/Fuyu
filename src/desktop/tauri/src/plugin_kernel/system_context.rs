use std::{
    collections::BTreeSet,
    sync::{
        atomic::{AtomicBool, Ordering},
        Arc, Mutex, OnceLock, PoisonError,
    },
    time::SystemTime,
};

use fuyu_kernel::plugin_kernel::system_context::{
    app_from_path, changed, idle_of, slept, wanted, ContextApp, ContextDisplays, ContextIdle,
    ContextNetwork, ContextPower, ContextPrimary, ContextSnapshot, EVENT, TICK,
};
use plugin_base::{host_service, ServeError};
use serde_json::{json, Value};
use tauri::AppHandle;

const SLOW_EVERY: u32 = 5;

struct Watch {
    events: BTreeSet<String>,
    stop: Arc<AtomicBool>,
}

static APP: OnceLock<AppHandle> = OnceLock::new();
static WATCH: Mutex<Option<Watch>> = Mutex::new(None);

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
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
            crate::system::keep_awake::set_on_battery(power.on_battery == Some(true));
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
