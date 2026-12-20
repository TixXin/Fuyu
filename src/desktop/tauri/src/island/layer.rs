use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

use fuyu_kernel::home_dir::zorder_log::{self, ZOrderEvent};
use tauri::{AppHandle, Emitter, Manager};

const LAYER_EVENT: &str = "island-layer-changed";
const SHORTCUT_STATUS_EVENT: &str = "island-layer-shortcut-status";
const DROP_DELAY: Duration = Duration::from_millis(1200);

static FRONT: AtomicBool = AtomicBool::new(true);
static YIELDING: AtomicBool = AtomicBool::new(false);
static CHANGES: AtomicU64 = AtomicU64::new(0);
static APP: OnceLock<AppHandle> = OnceLock::new();
static PROBLEM: Mutex<Option<&'static str>> = Mutex::new(None);

pub(crate) fn allows_raise() -> bool {
    FRONT.load(Ordering::SeqCst) && !YIELDING.load(Ordering::SeqCst)
}

pub(crate) fn set_front(front: bool) -> bool {
    FRONT.swap(front, Ordering::SeqCst)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn set_yielding(yielding: bool) {
    YIELDING.store(yielding, Ordering::SeqCst);
}

fn front() -> bool {
    FRONT.load(Ordering::SeqCst)
}

fn is_behind(visible: bool, front: bool) -> bool {
    visible && !front
}

pub(crate) fn behind(app: &AppHandle) -> bool {
    is_behind(crate::tray::island_visible(app), front())
}

#[cfg(target_os = "macos")]
pub(super) fn app() -> Option<&'static AppHandle> {
    APP.get()
}

pub(super) fn pressed() {
    if let Some(app) = APP.get().filter(|app| super::entry::is_open(app)) {
        toggle(app);
    }
}

fn toggle(app: &AppHandle) -> bool {
    let front = !front();
    change(app, front);
    front
}

fn record_zorder(app: &AppHandle, event: ZOrderEvent<'_>) {
    if let Ok(home) = crate::home_dir::fuyu_home(app.path()) {
        zorder_log::record(&home, env!("CARGO_PKG_VERSION"), event);
    }
}

fn change(app: &AppHandle, front: bool) {
    if set_front(front) != front {
        record_zorder(app, ZOrderEvent::LayerChange { front });
    }
    #[cfg(windows)]
    super::topmost_guard::reset_state();
    let stamp = CHANGES.fetch_add(1, Ordering::SeqCst) + 1;
    let _ = app.emit(LAYER_EVENT, front);
    crate::tray::refresh_now(app);
    if front {
        apply(app);
    } else {
        drop_later(app, stamp);
    }
}

fn drop_later(app: &AppHandle, stamp: u64) {
    let handle = app.clone();
    let spawned = thread::Builder::new().name("island-layer-drop".into()).spawn(move || {
        thread::sleep(DROP_DELAY);
        if CHANGES.load(Ordering::SeqCst) == stamp {
            apply(&handle);
        }
    });
    if spawned.is_err() {
        apply(app);
    }
}

pub(crate) fn bring_front(app: &AppHandle) {
    if !front() {
        change(app, true);
    }
}

fn apply(app: &AppHandle) {
    let raise = allows_raise();
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || place(&handle, raise));
}

#[cfg(windows)]
fn place(app: &AppHandle, raise: bool) {
    if let Ok(island) = super::main_window(app).and_then(|window| window.hwnd().map_err(|error| error.to_string())) {
        let ok = crate::win32::z_order::set_topmost(island, raise);
        record_zorder(app, ZOrderEvent::LayerApply { front: raise, ok });
        if !ok {
            eprintln!("could not move the island to the {} layer", if raise { "front" } else { "bottom" });
        }
    }
}

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum IslandPanelLayer {
    AboveMenuBar,
    Normal,
}

#[cfg(any(target_os = "macos", test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LayerTransition {
    pub(crate) layer: IslandPanelLayer,
    pub(crate) restore_stage: bool,
    pub(crate) order_front: bool,
    pub(crate) order_back: bool,
    pub(crate) invalidate_frame_cache: bool,
}

#[cfg(any(target_os = "macos", test))]
pub(crate) fn plan_layer_transition(raise: bool, visible: bool, is_dragging: bool) -> LayerTransition {
    if raise {
        LayerTransition {
            layer: IslandPanelLayer::AboveMenuBar,
            restore_stage: !is_dragging,
            order_front: visible,
            order_back: false,
            invalidate_frame_cache: true,
        }
    } else {
        LayerTransition {
            layer: IslandPanelLayer::Normal,
            restore_stage: false,
            order_front: false,
            order_back: visible,
            invalidate_frame_cache: true,
        }
    }
}

#[cfg(target_os = "macos")]
fn place(app: &AppHandle, raise: bool) {
    let state = super::state::read_window_state();
    let visible = crate::macos::island_panel::is_panel_visible(app, super::WINDOW_LABEL);
    let plan = plan_layer_transition(raise, visible, state.is_dragging);
    let above_menu_bar = matches!(plan.layer, IslandPanelLayer::AboveMenuBar);
    crate::macos::island_panel::set_island_panel_level(app, super::WINDOW_LABEL, above_menu_bar);
    if plan.restore_stage {
        if let Ok(window) = super::main_window(app) {
            if let Err(error) = super::apply_stage_geometry(&window, state, false) {
                eprintln!("could not restore the island position after raising its layer: {error}");
            }
        }
    }
    if plan.order_front {
        crate::macos::island_panel::order_panel_front(app, super::WINDOW_LABEL);
    } else if plan.order_back {
        crate::macos::island_panel::order_panel_back(app, super::WINDOW_LABEL);
    }
    if plan.invalidate_frame_cache {
        super::passthrough::note_main_window_dirty();
    }
    record_zorder(app, ZOrderEvent::LayerApply { front: raise, ok: true });
}

pub(super) fn report(problem: Option<&'static str>) {
    let changed = {
        let mut slot = PROBLEM.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::replace(&mut *slot, problem) != problem
    };
    if let (true, Some(app)) = (changed, APP.get()) {
        let _ = app.emit(SHORTCUT_STATUS_EVENT, problem);
    }
}

#[cfg(windows)]
pub(crate) fn coexist_refresh() {
    super::layer_hotkey::refresh_later();
}

pub(super) fn set_shortcut(app: &AppHandle, shortcut: Option<String>) -> Result<(), String> {
    let _ = APP.set(app.clone());
    super::layer_hotkey::configure(shortcut)
}

#[tauri::command]
pub fn get_island_layer_shortcut_problem() -> Option<&'static str> {
    *PROBLEM.lock().unwrap_or_else(PoisonError::into_inner)
}

#[tauri::command]
pub fn get_island_layer() -> bool {
    front()
}

#[tauri::command]
pub fn toggle_island_layer(app: AppHandle) -> bool {
    let _ = APP.set(app.clone());
    toggle(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_island_may_rise_only_when_it_is_in_front_and_not_yielding() {
        set_front(true);
        set_yielding(false);
        assert!(allows_raise());
        set_yielding(true);
        assert!(!allows_raise());
        set_yielding(false);
        set_front(false);
        assert!(!allows_raise());
        set_front(true);
        assert!(allows_raise());
    }

    #[test]
    fn the_island_counts_as_behind_only_while_it_is_shown_and_sent_back() {
        assert!(is_behind(true, false));
        assert!(!is_behind(true, true));
        assert!(!is_behind(false, false));
        assert!(!is_behind(false, true));
    }

    #[test]
    fn raising_the_island_restores_above_menu_bar_layer_and_stage_position() {
        assert_eq!(
            plan_layer_transition(true, true, false),
            LayerTransition {
                layer: IslandPanelLayer::AboveMenuBar,
                restore_stage: true,
                order_front: true,
                order_back: false,
                invalidate_frame_cache: true,
            }
        );
    }

    #[test]
    fn raising_while_hidden_repositions_silently_without_showing_or_disturbing_drag() {
        assert_eq!(
            plan_layer_transition(true, false, false),
            LayerTransition {
                layer: IslandPanelLayer::AboveMenuBar,
                restore_stage: true,
                order_front: false,
                order_back: false,
                invalidate_frame_cache: true,
            }
        );
        assert_eq!(
            plan_layer_transition(true, true, true),
            LayerTransition {
                layer: IslandPanelLayer::AboveMenuBar,
                restore_stage: false,
                order_front: true,
                order_back: false,
                invalidate_frame_cache: true,
            }
        );
    }

    #[test]
    fn lowering_the_island_drops_to_normal_layer_without_repositioning() {
        assert_eq!(
            plan_layer_transition(false, true, false),
            LayerTransition {
                layer: IslandPanelLayer::Normal,
                restore_stage: false,
                order_front: false,
                order_back: true,
                invalidate_frame_cache: true,
            }
        );
        assert_eq!(
            plan_layer_transition(false, false, false),
            LayerTransition {
                layer: IslandPanelLayer::Normal,
                restore_stage: false,
                order_front: false,
                order_back: false,
                invalidate_frame_cache: true,
            }
        );
    }
}
