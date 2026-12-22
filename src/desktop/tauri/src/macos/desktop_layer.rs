use objc2_app_kit::{NSWindowAnimationBehavior, NSWindowCollectionBehavior};
use objc2_core_foundation::{CFArray, CFDictionary, CFRetained, CFString, CFType};
use objc2_core_graphics::{
    kCGWindowBounds, kCGWindowLayer, kCGWindowOwnerPID, CGWindowLevelForKey, CGWindowLevelKey,
    CGWindowListCopyWindowInfo, CGWindowListOption,
};
use tauri::{Manager, WebviewWindow};
use tauri_nspanel::{tauri_panel, CollectionBehavior, ManagerExt, StyleMask, WebviewWindowExt};

use super::fullscreen::{bounds, number};
use crate::desktop_widgets::geometry::{desktop_window_level, rect_occludes_work_area};

tauri_panel! {
    panel!(DesktopWidgetPanel {
        config: {
            can_become_key_window: false,
            is_floating_panel: false
        }
    })
}

fn desktop_collection_behavior() -> NSWindowCollectionBehavior {
    CollectionBehavior::new()
        .can_join_all_spaces()
        .stationary()
        .ignores_cycle()
        .into()
}

fn desktop_level() -> i64 {
    desktop_window_level(CGWindowLevelForKey(CGWindowLevelKey::DesktopIconWindowLevelKey))
}

pub(crate) fn attach_to_desktop(window: &WebviewWindow) -> Result<(), String> {
    let panel = match window.app_handle().get_webview_panel(window.label()) {
        Ok(existing) => existing,
        Err(_) => window
            .to_panel::<DesktopWidgetPanel>()
            .map_err(|error| format!("Could not convert {} to desktop panel: {error}", window.label()))?,
    };
    panel.as_panel().setAnimationBehavior(NSWindowAnimationBehavior::None);
    panel.set_floating_panel(false);
    panel.set_level(desktop_level());
    panel.set_hides_on_deactivate(false);
    panel.set_has_shadow(false);
    panel.set_opaque(false);
    panel.set_transparent(true);
    panel.set_collection_behavior(desktop_collection_behavior());
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .map_err(|error| format!("Could not make {} non-activating: {error:?}", window.label()))?;
    panel.set_ignores_mouse_events(true);
    panel.as_panel().orderBack(None);
    Ok(())
}

pub(crate) fn send_to_bottom(window: &WebviewWindow) -> bool {
    let Ok(panel) = window.app_handle().get_webview_panel(window.label()) else {
        return false;
    };
    panel.set_level(desktop_level());
    panel.as_panel().orderBack(None);
    true
}

pub(crate) fn detach_from_desktop(window: &WebviewWindow) {
    super::island_panel::forget_panel(window.app_handle(), window.label());
}

pub(crate) fn set_click_through(window: &WebviewWindow, through: bool) -> bool {
    window.set_ignore_cursor_events(through).is_ok()
}

pub(crate) fn is_work_area_occluded(skip_process: u32, work: (i32, i32, i32, i32)) -> bool {
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else {
        return false;
    };
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(list) };
    let (layer_key, pid_key, bounds_key) = unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowBounds) };
    let own_pid = i64::from(skip_process);
    list.iter().any(|info| {
        if number(&info, layer_key) != Some(0) || number(&info, pid_key) == Some(own_pid) {
            return false;
        }
        bounds(&info, bounds_key).is_some_and(|area| {
            let left = area.x.round() as i32;
            let top = area.y.round() as i32;
            let right = (area.x + area.width).round() as i32;
            let bottom = (area.y + area.height).round() as i32;
            rect_occludes_work_area((left, top, right, bottom), work)
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_level_is_above_the_finder_icons_that_take_the_clicks_and_below_every_app_window() {
        assert!(desktop_level() > i64::from(CGWindowLevelForKey(CGWindowLevelKey::DesktopIconWindowLevelKey)));
        assert!(desktop_level() < i64::from(CGWindowLevelForKey(CGWindowLevelKey::NormalWindowLevelKey)));
    }

    #[test]
    fn collection_behavior_pins_to_all_spaces_and_stays_out_of_mission_control() {
        let behavior = desktop_collection_behavior();
        assert!(behavior.contains(NSWindowCollectionBehavior::CanJoinAllSpaces));
        assert!(behavior.contains(NSWindowCollectionBehavior::Stationary));
        assert!(behavior.contains(NSWindowCollectionBehavior::IgnoresCycle));
        assert!(!behavior.contains(NSWindowCollectionBehavior::FullScreenAuxiliary));
        assert!(!behavior.contains(NSWindowCollectionBehavior::ParticipatesInCycle));
    }
}
