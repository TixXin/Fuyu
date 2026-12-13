use serde::Deserialize;
use serde_json::json;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use tauri::AppHandle;

use global_hotkey::hotkey::HotKey;

use crate::{
    clipboard_history::{parse_shortcut_binding, to_hotkey},
    island,
    macos::hotkeys,
};

const HOTKEY_EVENT: &str = "agent-approval-hotkey";

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ApprovalHotkey {
    action: String,
    shortcut: String,
}

#[derive(Default)]
struct State {
    app: Option<AppHandle>,
    wanted: Vec<ApprovalHotkey>,
    registered: Vec<HotKey>,
}

fn state() -> MutexGuard<'static, State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
pub fn set_agent_approval_hotkeys(app: AppHandle, hotkeys: Vec<ApprovalHotkey>) {
    {
        let mut state = state();
        if state.wanted == hotkeys {
            return;
        }
        state.wanted = hotkeys;
        state.app.get_or_insert(app.clone());
    }
    if super::background::switched_on() {
        let _ = app.run_on_main_thread(apply);
    }
}

pub(super) fn start() {
    let app = state().app.clone();
    if let Some(app) = app {
        let _ = app.run_on_main_thread(apply);
    }
}

pub(super) fn stop() {
    let app = state().app.clone();
    if let Some(app) = app {
        let _ = app.run_on_main_thread(release);
    }
}

pub(super) fn running() -> bool {
    !state().registered.is_empty()
}

fn release() {
    let old = std::mem::take(&mut state().registered);
    for hotkey in old {
        hotkeys::unregister(hotkey);
    }
}

fn apply() {
    if !super::background::switched_on() {
        release();
        return;
    }
    let (old, wanted, app) = {
        let mut state = state();
        (std::mem::take(&mut state.registered), state.wanted.clone(), state.app.clone())
    };
    for hotkey in old {
        hotkeys::unregister(hotkey);
    }
    let mut registered = Vec::new();
    for wanted in wanted {
        let Some(hotkey) = parse_shortcut_binding(&wanted.shortcut).as_ref().and_then(to_hotkey) else { continue };
        let app = app.clone();
        let action = wanted.action;
        let pressed = move || {
            if let Some(app) = &app {
                let _ = island::entry::open(app, island::entry::Reveal::AsIs, HOTKEY_EVENT, json!({ "action": action }));
            }
        };
        if hotkeys::register(hotkey, pressed).is_ok() {
            registered.push(hotkey);
        }
    }
    state().registered = registered;
}
