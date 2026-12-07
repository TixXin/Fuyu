use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, OnceLock, PoisonError,
};

use global_hotkey::hotkey::HotKey;
use tauri::{AppHandle, Emitter};

use super::session;
use super::shortcuts::{default_shortcuts, plan, ShortcutAction, ShortcutConfig, ShortcutStatus, STATUS_EVENT};
use crate::clipboard_history::{to_hotkey, ShortcutBinding};
use crate::macos::hotkeys;

static APP: OnceLock<AppHandle> = OnceLock::new();
static ENABLED: AtomicBool = AtomicBool::new(false);
static STARTED: AtomicBool = AtomicBool::new(false);
static CONFIG: Mutex<Option<Vec<ShortcutConfig>>> = Mutex::new(None);
static REGISTERED: Mutex<Vec<HotKey>> = Mutex::new(Vec::new());
static STATUS: Mutex<Vec<ShortcutStatus>> = Mutex::new(Vec::new());

pub(super) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
}

pub(super) fn start() -> Result<(), String> {
    STARTED.store(true, Ordering::SeqCst);
    refresh_on_main_thread();
    Ok(())
}

pub(super) fn stop() {
    STARTED.store(false, Ordering::SeqCst);
    refresh_on_main_thread();
}

pub(super) fn running() -> bool {
    STARTED.load(Ordering::SeqCst)
}

pub(super) fn is_enabled() -> bool {
    ENABLED.load(Ordering::SeqCst)
}

pub(super) fn configure(enabled: bool, shortcuts: Option<Vec<ShortcutConfig>>, _print_screen: Option<bool>) {
    if let Some(shortcuts) = shortcuts {
        *CONFIG.lock().unwrap_or_else(PoisonError::into_inner) = Some(shortcuts);
    }
    ENABLED.store(enabled, Ordering::SeqCst);
    refresh_on_main_thread();
}

pub(super) fn status() -> Vec<ShortcutStatus> {
    STATUS.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

fn refresh_on_main_thread() {
    if let Some(app) = APP.get() {
        let _ = app.run_on_main_thread(refresh);
    }
}

fn refresh() {
    for hotkey in REGISTERED.lock().unwrap_or_else(PoisonError::into_inner).drain(..) {
        hotkeys::unregister(hotkey);
    }
    let mut problems = Vec::new();
    if STARTED.load(Ordering::SeqCst) && ENABLED.load(Ordering::SeqCst) {
        let config = CONFIG.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap_or_else(default_shortcuts);
        let (bindings, planned) = plan(&config);
        problems = planned;
        let mut registered = Vec::new();
        for binding in bindings {
            let action = binding.action;
            let shortcut = ShortcutBinding { label: String::new(), modifiers: binding.modifiers, key_code: binding.key_code };
            let Some(hotkey) = to_hotkey(&shortcut) else {
                problems.push(ShortcutStatus { action, problem: "invalid" });
                continue;
            };
            match hotkeys::register(hotkey, move || run_action(action)) {
                Ok(()) => registered.push(hotkey),
                Err(_) => problems.push(ShortcutStatus { action, problem: "taken" }),
            }
        }
        *REGISTERED.lock().unwrap_or_else(PoisonError::into_inner) = registered;
    }
    *STATUS.lock().unwrap_or_else(PoisonError::into_inner) = problems.clone();
    if let Some(app) = APP.get() {
        let _ = app.emit(STATUS_EVENT, problems);
    }
}

fn run_action(action: ShortcutAction) {
    super::timing::since_last(&format!("pressed {action:?}"));
    let Some(app) = APP.get() else { return };
    if !STARTED.load(Ordering::SeqCst) || !ENABLED.load(Ordering::SeqCst) {
        return;
    }
    if action == ShortcutAction::Record && crate::recording::is_busy() {
        crate::recording::stop_in_background(app);
        return;
    }
    if action == ShortcutAction::Delayed {
        if !super::delay::cancel(app) {
            super::delay::start(app, None);
        }
        return;
    }
    match action.mode() {
        Some(mode) => {
            super::delay::cancel(app);
            session::start(app, mode);
        }
        None => super::pin::toggle_all(app),
    }
}
