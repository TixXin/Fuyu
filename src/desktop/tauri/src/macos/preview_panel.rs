use std::sync::atomic::{AtomicBool, Ordering};

use tauri::{Manager, WebviewWindow};
use tauri_nspanel::{ManagerExt, PanelLevel};

const LEVELS_ABOVE_MENU_BAR: i64 = 3;

static CAN_BECOME_KEY: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct KeyTransition {
    clear_hover_before: bool,
    can_become_key: bool,
    make_key: bool,
    resign_key: bool,
    enable_hover_after: bool,
}

fn plan_take_keys(on: bool, visible: bool) -> KeyTransition {
    if on {
        KeyTransition {
            clear_hover_before: true,
            can_become_key: true,
            make_key: true,
            resign_key: false,
            enable_hover_after: false,
        }
    } else {
        KeyTransition {
            clear_hover_before: true,
            can_become_key: false,
            make_key: false,
            resign_key: true,
            enable_hover_after: visible,
        }
    }
}

fn should_enable_hover_on_show(editing: bool) -> bool {
    !editing
}

pub(super) fn can_become_key() -> bool {
    CAN_BECOME_KEY.load(Ordering::SeqCst)
}

pub(super) fn reset_can_become_key() {
    CAN_BECOME_KEY.store(false, Ordering::SeqCst);
}

fn ensure_panel(window: &WebviewWindow) -> bool {
    let app = window.app_handle();
    let label = window.label();
    if app.get_webview_panel(label).is_ok() {
        return true;
    }
    if let Err(error) = super::island_panel::make_preview_panel(window) {
        eprintln!("failed to create the clipboard preview panel: {error}");
        return false;
    }
    true
}

pub(crate) fn show(window: &WebviewWindow) -> Result<(), String> {
    let app = window.app_handle().clone();
    let target = window.clone();
    let label = window.label().to_string();
    window
        .run_on_main_thread(move || {
            let _ = ensure_panel(&target);
            if let Ok(panel) = app.get_webview_panel(&label) {
                panel.set_level(PanelLevel::MainMenu.value() + LEVELS_ABOVE_MENU_BAR);
            }
            if !super::island_panel::show_panel_without_key(&app, &label) {
                let _ = target.show();
            }
            if should_enable_hover_on_show(can_become_key()) {
                super::island_panel::enable_hover_key_look_now(&app, &label);
            }
        })
        .map_err(|error| error.to_string())
}

pub(crate) fn hide(window: &WebviewWindow) {
    let app = window.app_handle().clone();
    let fallback = window.clone();
    let label = window.label().to_string();
    let _ = window.run_on_main_thread(move || {
        super::island_panel::clear_hover_key_look_now(&app, &label);
        if !super::island_panel::hide_panel(&app, &label) {
            let _ = fallback.hide();
        }
    });
}

pub(crate) fn take_keys(window: &WebviewWindow, on: bool) {
    let app = window.app_handle();
    let label = window.label();
    if !ensure_panel(window) {
        CAN_BECOME_KEY.store(on, Ordering::SeqCst);
        return;
    }
    let Ok(panel) = app.get_webview_panel(label) else {
        CAN_BECOME_KEY.store(on, Ordering::SeqCst);
        return;
    };
    let plan = plan_take_keys(on, panel.is_visible());
    if plan.clear_hover_before {
        super::island_panel::clear_hover_key_look_now(app, label);
    }
    CAN_BECOME_KEY.store(plan.can_become_key, Ordering::SeqCst);
    if plan.make_key {
        panel.make_key_and_order_front();
    }
    if plan.resign_key {
        panel.resign_key_window();
    }
    if plan.enable_hover_after && panel.is_visible() {
        super::island_panel::enable_hover_key_look_now(app, label);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::{can_become_key, plan_take_keys, reset_can_become_key, should_enable_hover_on_show, KeyTransition, CAN_BECOME_KEY};

    #[test]
    fn preview_key_flag_defaults_false_and_resets() {
        reset_can_become_key();
        assert!(!can_become_key());
        CAN_BECOME_KEY.store(true, Ordering::SeqCst);
        assert!(can_become_key());
        reset_can_become_key();
        assert!(!can_become_key());
    }

    #[test]
    fn entering_edit_clears_hover_before_taking_real_key() {
        assert_eq!(
            plan_take_keys(true, true),
            KeyTransition {
                clear_hover_before: true,
                can_become_key: true,
                make_key: true,
                resign_key: false,
                enable_hover_after: false,
            }
        );
    }

    #[test]
    fn leaving_edit_restores_hover_only_while_visible() {
        assert_eq!(
            plan_take_keys(false, true),
            KeyTransition {
                clear_hover_before: true,
                can_become_key: false,
                make_key: false,
                resign_key: true,
                enable_hover_after: true,
            }
        );
        assert_eq!(
            plan_take_keys(false, false),
            KeyTransition {
                clear_hover_before: true,
                can_become_key: false,
                make_key: false,
                resign_key: true,
                enable_hover_after: false,
            }
        );
    }

    #[test]
    fn show_enables_hover_only_outside_edit_mode() {
        assert!(should_enable_hover_on_show(false));
        assert!(!should_enable_hover_on_show(true));
    }
}
