use std::sync::atomic::{AtomicBool, Ordering};

use objc2_app_kit::{NSApplicationActivationOptions, NSRunningApplication, NSWindowAnimationBehavior};
use tauri::{Manager, WebviewWindow};
use tauri_nspanel::{tauri_panel, CollectionBehavior, ManagerExt, PanelHandle, PanelLevel, StyleMask, WebviewWindowExt};

static SUPPRESS_PANEL_KEY: AtomicBool = AtomicBool::new(false);

struct PanelKeySuppressionGuard(bool);

impl Drop for PanelKeySuppressionGuard {
    fn drop(&mut self) {
        SUPPRESS_PANEL_KEY.store(self.0, Ordering::SeqCst);
    }
}

pub(crate) fn with_panel_key_suppressed<T>(run: impl FnOnce() -> T) -> T {
    let previous = SUPPRESS_PANEL_KEY.swap(true, Ordering::SeqCst);
    let _guard = PanelKeySuppressionGuard(previous);
    run()
}

fn panels_can_become_key() -> bool {
    !SUPPRESS_PANEL_KEY.load(Ordering::SeqCst)
}

tauri_panel! {
    panel!(IslandPanel {
        config: {
            can_become_key_window: panels_can_become_key(),
            is_floating_panel: true
        }
    })

    panel!(PopupPanel {
        config: {
            can_become_key_window: panels_can_become_key(),
            is_floating_panel: true
        }
    })

    panel!(PreviewPanel {
        config: {
            can_become_key_window: super::preview_panel::can_become_key() && panels_can_become_key(),
            is_floating_panel: true
        }
    })

    panel!(OverlayPanel {
        config: {
            can_become_key_window: panels_can_become_key(),
            is_floating_panel: true
        }
    })

    panel!(PluginPanel {
        config: {
            can_become_key_window: panels_can_become_key(),
            is_floating_panel: true
        }
    })
}

static HOVER_KEY_LOOK: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());

fn panel_key(panel: &objc2_app_kit::NSPanel) -> usize {
    std::ptr::from_ref(panel) as usize
}

fn has_hover_key_look(key: usize) -> bool {
    HOVER_KEY_LOOK.lock().is_ok_and(|list| list.contains(&key))
}

fn swap_hover_key_look(key: usize, on: bool) -> bool {
    let mut list = HOVER_KEY_LOOK.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let was = list.contains(&key);
    if on && !was {
        list.push(key);
    } else if !on {
        list.retain(|entry| *entry != key);
    }
    was
}

objc2::define_class!(
    #[unsafe(super(RawIslandPanel, objc2_app_kit::NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, objc2_foundation::NSObject))]
    #[name = "FuyuHoveredIslandPanel"]
    struct HoveredIslandPanel;

    unsafe impl NSObjectProtocol for HoveredIslandPanel {}

    impl HoveredIslandPanel {
        #[unsafe(method(isKeyWindow))]
        fn is_key_window(&self) -> bool {
            let real: bool = unsafe { objc2::msg_send![super(self), isKeyWindow] };
            real || has_hover_key_look(std::ptr::from_ref(self) as usize)
        }

        #[unsafe(method(fuyuHasRealKey))]
        fn has_real_key(&self) -> bool {
            unsafe { objc2::msg_send![super(self), isKeyWindow] }
        }
    }
);

objc2::define_class!(
    #[unsafe(super(RawPreviewPanel, objc2_app_kit::NSPanel, objc2_app_kit::NSWindow, objc2_app_kit::NSResponder, objc2_foundation::NSObject))]
    #[name = "FuyuHoveredPreviewPanel"]
    struct HoveredPreviewPanel;

    unsafe impl NSObjectProtocol for HoveredPreviewPanel {}

    impl HoveredPreviewPanel {
        #[unsafe(method(isKeyWindow))]
        fn is_key_window(&self) -> bool {
            let real: bool = unsafe { objc2::msg_send![super(self), isKeyWindow] };
            real || has_hover_key_look(std::ptr::from_ref(self) as usize)
        }

        #[unsafe(method(fuyuHasRealKey))]
        fn has_real_key(&self) -> bool {
            unsafe { objc2::msg_send![super(self), isKeyWindow] }
        }
    }
);

const LEVELS_ABOVE_MENU_BAR: i64 = 3;
const OVERLAY_ABOVE_ISLAND: i64 = 1;
const STARTUP_WAKE_STEP: std::time::Duration = std::time::Duration::from_millis(1500);
const STARTUP_WAKE_LIMIT: u32 = 40;

pub(crate) fn make_overlay_panel(window: &WebviewWindow) -> Result<u32, String> {
    let panel = window.to_panel::<OverlayPanel>().map_err(|error| error.to_string())?;
    panel.as_panel().setAnimationBehavior(NSWindowAnimationBehavior::None);
    panel.set_level(PanelLevel::MainMenu.value() + LEVELS_ABOVE_MENU_BAR + OVERLAY_ABOVE_ISLAND);
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .can_join_all_spaces()
            .stationary()
            .full_screen_auxiliary()
            .ignores_cycle()
            .into(),
    );
    panel.set_has_shadow(false);
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .map_err(|error| format!("Could not make the screenshot overlay a non-activating panel: {error:?}"))?;
    u32::try_from(panel.as_panel().windowNumber()).map_err(|_| "The screenshot overlay has no window number yet.".to_string())
}

const POPUP_ABOVE_ISLAND: i64 = 1;

pub(crate) fn make_popup_panel(window: &WebviewWindow) -> Result<(), String> {
    let panel = window.to_panel::<PopupPanel>().map_err(|error| error.to_string())?;
    float_above_island(window, &panel)
}

pub(crate) fn make_side_dock_panel(window: &WebviewWindow) -> Result<(), String> {
    let panel = window.to_panel::<IslandPanel>().map_err(|error| error.to_string())?;
    panel.set_level(PanelLevel::MainMenu.value() + LEVELS_ABOVE_MENU_BAR);
    panel.set_hides_on_deactivate(false);
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .can_join_all_spaces()
            .stationary()
            .full_screen_auxiliary()
            .ignores_cycle()
            .into(),
    );
    panel.set_has_shadow(false);
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .map_err(|error| format!("Could not make {} a non-activating panel: {error:?}", window.label()))?;
    panel.as_panel().setBecomesKeyOnlyIfNeeded(true);
    panel.as_panel().setAcceptsMouseMovedEvents(true);
    if let Err(error) = look_key_while_hovered(panel.as_panel(), window.label()) {
        eprintln!("{error}");
    }
    Ok(())
}

pub(crate) fn make_preview_panel(window: &WebviewWindow) -> Result<(), String> {
    super::preview_panel::reset_can_become_key();
    let panel = window.to_panel::<PreviewPanel>().map_err(|error| error.to_string())?;
    float_above_island(window, &panel)?;
    panel.as_panel().setAcceptsMouseMovedEvents(true);
    if let Err(error) = look_preview_key_while_hovered(panel.as_panel(), window.label()) {
        eprintln!("{error}");
    }
    super::top_space::allow_background_cursor();
    Ok(())
}

pub(crate) fn configure_plugin_panel(
    window: &WebviewWindow,
    non_activating: bool,
    above_fullscreen: bool,
    always_on_top: bool,
    focusable: bool,
) -> Result<(), String> {
    let needs_panel = non_activating || above_fullscreen;
    let existing = window.app_handle().get_webview_panel(window.label()).ok();
    let panel = match existing {
        Some(panel) => panel,
        None if needs_panel => window.to_panel::<PluginPanel>().map_err(|error| error.to_string())?,
        None => return Ok(()),
    };
    let level = if above_fullscreen {
        PanelLevel::MainMenu.value() + 1
    } else if always_on_top {
        PanelLevel::Floating.value()
    } else {
        PanelLevel::Normal.value()
    };
    panel.set_level(level);
    panel.set_floating_panel(above_fullscreen || always_on_top);
    panel.set_hides_on_deactivate(false);
    panel.set_has_shadow(false);
    let behavior = if above_fullscreen {
        CollectionBehavior::new()
            .can_join_all_spaces()
            .full_screen_auxiliary()
            .ignores_cycle()
            .into()
    } else if non_activating {
        CollectionBehavior::new()
            .can_join_all_spaces()
            .ignores_cycle()
            .into()
    } else {
        CollectionBehavior::new().into()
    };
    panel.set_collection_behavior(behavior);
    let mask = if non_activating {
        panel.as_panel().styleMask() | objc2_app_kit::NSWindowStyleMask::NonactivatingPanel
    } else {
        panel.as_panel().styleMask() & !objc2_app_kit::NSWindowStyleMask::NonactivatingPanel
    };
    let _ = panel.set_style_mask(mask);
    panel.as_panel().setBecomesKeyOnlyIfNeeded(non_activating || !focusable);
    Ok(())
}

pub(crate) fn set_window_opacity(window: &WebviewWindow, opacity: f64) {
    let clamped = opacity.clamp(0.15, 1.0);
    if let Ok(raw) = window.ns_window() {
        if !raw.is_null() {
            let ns_window = unsafe { &*(raw as *const objc2_app_kit::NSWindow) };
            ns_window.setAlphaValue(clamped);
        }
    }
}

fn with_native_window<T>(window: &WebviewWindow, run: impl FnOnce(&objc2_app_kit::NSWindow) -> T) -> Result<T, String> {
    let raw = window.ns_window().map_err(|error| error.to_string())?;
    unsafe { raw.cast::<objc2_app_kit::NSWindow>().as_ref() }
        .map(run)
        .ok_or_else(|| format!("{} has no native window yet.", window.label()))
}

pub(crate) fn watch_pointer(window: &WebviewWindow, report: impl Fn(bool) + 'static) -> Result<(), String> {
    with_native_window(window, |native| super::window_pointer::watch_window_pointer(native, report))?
}

pub(crate) fn recheck_pointer(window: &WebviewWindow) {
    let _ = with_native_window(window, super::window_pointer::recheck_window_pointer);
}

pub(crate) fn repeat_pointer(window: &WebviewWindow) {
    let _ = with_native_window(window, super::window_pointer::repeat_window_pointer);
}

fn float_above_island(window: &WebviewWindow, panel: &PanelHandle<tauri::Wry>) -> Result<(), String> {
    panel.set_level(PanelLevel::MainMenu.value() + LEVELS_ABOVE_MENU_BAR + POPUP_ABOVE_ISLAND);
    panel.set_hides_on_deactivate(false);
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .move_to_active_space()
            .full_screen_auxiliary()
            .ignores_cycle()
            .into(),
    );
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .map_err(|error| format!("Could not make {} a non-activating panel: {error:?}", window.label()))
}

pub(crate) fn forget_panel<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        let (handle, label) = (app.clone(), label.to_string());
        let _ = app.run_on_main_thread(move || forget_panel(&handle, &label));
        return;
    };
    if let Ok(panel) = app.get_webview_panel(label) {
        swap_hover_key_look(panel_key(panel.as_panel()), false);
        panel.resign_key_window();
        panel.hide();
        super::island_glass::detach_window_glass(panel.as_panel(), mtm);
        let mask = panel.as_panel().styleMask() & !objc2_app_kit::NSWindowStyleMask::NonactivatingPanel;
        let _ = panel.set_style_mask(mask);
        let _ = panel.to_window();
    }
}

pub(crate) fn show_panel_without_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> bool {
    let Ok(panel) = app.get_webview_panel(label) else {
        return false;
    };
    panel.show();
    true
}

pub(crate) fn make_panel_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> bool {
    let Ok(panel) = app.get_webview_panel(label) else {
        return false;
    };
    panel.make_key_and_order_front();
    true
}

pub(crate) fn hide_panel<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> bool {
    let Ok(panel) = app.get_webview_panel(label) else {
        return false;
    };
    with_panel_key_suppressed(|| {
        panel.hide();
    });
    true
}

pub(crate) fn is_panel_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> bool {
    app.get_webview_panel(label).is_ok_and(|panel| panel.as_panel().isKeyWindow())
}

pub(crate) fn make_panel(window: &WebviewWindow) -> Result<(), String> {
    let panel = window.to_panel::<IslandPanel>().map_err(|error| error.to_string())?;
    panel.set_level(PanelLevel::MainMenu.value() + LEVELS_ABOVE_MENU_BAR);
    panel.set_hides_on_deactivate(false);
    panel.set_collection_behavior(
        CollectionBehavior::new()
            .can_join_all_spaces()
            .stationary()
            .full_screen_auxiliary()
            .ignores_cycle()
            .into(),
    );
    panel.set_has_shadow(false);
    panel
        .add_style_mask(StyleMask::empty().nonactivating_panel().into())
        .map_err(|error| format!("Could not make the island a non-activating panel: {error:?}"))?;
    panel.as_panel().setBecomesKeyOnlyIfNeeded(true);
    panel.as_panel().setAcceptsMouseMovedEvents(true);
    if let Err(error) = look_key_while_hovered(panel.as_panel(), window.label()) {
        eprintln!("{error}");
    }
    super::top_space::allow_background_cursor();
    keep_startup_webview_awake(window.clone());
    Ok(())
}

fn keep_startup_webview_awake(window: WebviewWindow) {
    let _ = std::thread::Builder::new().name("island-startup-wake".into()).spawn(move || {
        for _ in 0..STARTUP_WAKE_LIMIT {
            std::thread::sleep(STARTUP_WAKE_STEP);
            if window.is_visible().unwrap_or(true) {
                break;
            }
            let _ = window.eval("0");
        }
    });
}

fn swap_panel_class(
    panel: &objc2_app_kit::NSPanel,
    label: &str,
    from: &objc2::runtime::AnyClass,
    to: &objc2::runtime::AnyClass,
) -> Result<(), String> {
    let object: &objc2::runtime::AnyObject = panel.as_ref();
    if !std::ptr::eq(object.class(), from) {
        return Err(format!("The {label} panel is a {}, so hover styles will need a click.", object.class().name().to_string_lossy()));
    }
    if from.instance_size() != to.instance_size() {
        return Err(format!("The hovered {label} panel class has a different size, so hover styles will need a click."));
    }
    unsafe { objc2::runtime::AnyObject::set_class(object, to) };
    Ok(())
}

fn look_key_while_hovered(panel: &objc2_app_kit::NSPanel, label: &str) -> Result<(), String> {
    swap_panel_class(
        panel,
        label,
        <RawIslandPanel as objc2::ClassType>::class(),
        <HoveredIslandPanel as objc2::ClassType>::class(),
    )
}

fn look_preview_key_while_hovered(panel: &objc2_app_kit::NSPanel, label: &str) -> Result<(), String> {
    swap_panel_class(
        panel,
        label,
        <RawPreviewPanel as objc2::ClassType>::class(),
        <HoveredPreviewPanel as objc2::ClassType>::class(),
    )
}

fn panel_has_real_key(window: &objc2_app_kit::NSPanel) -> bool {
    let hovered: bool = unsafe { objc2::msg_send![window, respondsToSelector: objc2::sel!(fuyuHasRealKey)] };
    if hovered {
        unsafe { objc2::msg_send![window, fuyuHasRealKey] }
    } else {
        window.isKeyWindow()
    }
}

fn post_become_key_if_not_real_key(window: &objc2_app_kit::NSPanel) {
    if panel_has_real_key(window) {
        return;
    }
    let center = objc2_foundation::NSNotificationCenter::defaultCenter();
    unsafe { center.postNotificationName_object(objc2_app_kit::NSWindowDidBecomeKeyNotification, Some(window)) };
}

pub(crate) fn enable_hover_key_look_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    let Ok(panel) = app.get_webview_panel(label) else {
        return;
    };
    let window = panel.as_panel();
    window.setAcceptsMouseMovedEvents(true);
    swap_hover_key_look(panel_key(window), true);
    post_become_key_if_not_real_key(window);
}

pub(crate) fn clear_hover_key_look_now<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    let Ok(panel) = app.get_webview_panel(label) else {
        return;
    };
    swap_hover_key_look(panel_key(panel.as_panel()), false);
}

pub(crate) fn set_hover_key_look<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str, on: bool) {
    let handle = app.clone();
    let label = label.to_string();
    let _ = app.run_on_main_thread(move || {
        let Ok(panel) = handle.get_webview_panel(&label) else {
            return;
        };
        if swap_hover_key_look(panel_key(panel.as_panel()), on) == on || !on {
            return;
        }
        post_become_key_if_not_real_key(panel.as_panel());
    });
}

pub(crate) fn island_has_real_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> bool {
    let Ok(panel) = app.get_webview_panel(label) else {
        return false;
    };
    panel_has_real_key(panel.as_panel())
}

pub(crate) fn refresh_top_space(window: &WebviewWindow) {
    let target = window.clone();
    let _ = window.run_on_main_thread(move || pin_to_top_space(&target));
}

fn pin_to_top_space(window: &WebviewWindow) {
    let Ok(panel) = window.app_handle().get_webview_panel(window.label()) else {
        return;
    };
    if let Ok(number) = u32::try_from(panel.as_panel().windowNumber()) {
        if number > 0 {
            super::top_space::pin(number);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MakeKeyHoverPlan {
    clear_before_make_key: bool,
    restore_after_make_key: bool,
}

fn plan_make_island_key(was_hovered: bool) -> MakeKeyHoverPlan {
    MakeKeyHoverPlan {
        clear_before_make_key: was_hovered,
        restore_after_make_key: was_hovered,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ReleaseRealKeyPlan {
    resign_key: bool,
    repost_hover_become_key: bool,
}

fn plan_release_real_key(has_real_key: bool, hovered: bool, visible: bool) -> ReleaseRealKeyPlan {
    ReleaseRealKeyPlan {
        resign_key: has_real_key,
        repost_hover_become_key: has_real_key && hovered && visible,
    }
}

pub(crate) fn make_island_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> Result<(), String> {
    let panel = app.get_webview_panel(label).map_err(|error| format!("The island panel is missing: {error:?}"))?;
    let key = panel_key(panel.as_panel());
    let plan = plan_make_island_key(has_hover_key_look(key));
    if plan.clear_before_make_key {
        swap_hover_key_look(key, false);
    }
    panel.make_key_window();
    if plan.restore_after_make_key {
        swap_hover_key_look(key, true);
    }
    Ok(())
}

pub(crate) fn release_collapsed_real_key<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    let Ok(panel) = app.get_webview_panel(label) else {
        return;
    };
    let window = panel.as_panel();
    let plan = plan_release_real_key(
        panel_has_real_key(window),
        has_hover_key_look(panel_key(window)),
        panel.is_visible(),
    );
    if plan.resign_key {
        with_panel_key_suppressed(|| {
            panel.resign_key_window();
        });
    }
    if plan.repost_hover_become_key {
        post_become_key_if_not_real_key(window);
    }
}

pub(crate) fn hand_key_back<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str, pid: i32) {
    with_panel_key_suppressed(|| {
        if let Ok(panel) = app.get_webview_panel(label) {
            panel.resign_key_window();
        }
        if let Some(running) = NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
            running.activateWithOptions(NSApplicationActivationOptions::empty());
        }
    });
    if let Ok(panel) = app.get_webview_panel(label) {
        let window = panel.as_panel();
        if has_hover_key_look(panel_key(window)) && panel.is_visible() {
            post_become_key_if_not_real_key(window);
        }
    }
}

pub(crate) fn release_panel_key_for_paste<R: tauri::Runtime>(
    app: &tauri::AppHandle<R>,
    label: &str,
    pid: i32,
    keep_visible: bool,
) -> bool {
    if let Ok(panel) = app.get_webview_panel(label) {
        if keep_visible {
            if panel.as_panel().isKeyWindow() {
                with_panel_key_suppressed(|| {
                    panel.hide();
                    panel.show();
                });
            }
        } else if panel.is_visible() {
            hide_panel(app, label);
        }
    }
    NSRunningApplication::runningApplicationWithProcessIdentifier(pid)
        .is_some_and(|running| running.activateWithOptions(NSApplicationActivationOptions::empty()))
}

#[cfg(debug_assertions)]
pub(crate) fn debug_app_focus_state() -> (bool, Option<String>) {
    let Some(mtm) = objc2::MainThreadMarker::new() else {
        return (false, None);
    };
    let ns_app = objc2_app_kit::NSApplication::sharedApplication(mtm);
    let key = ns_app.keyWindow().map(|window| window.title().to_string());
    (ns_app.isActive(), key)
}

pub(crate) fn is_panel_visible<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) -> bool {
    app.get_webview_panel(label).is_ok_and(|panel| panel.is_visible())
}

pub(crate) fn set_island_panel_level<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str, above_menu_bar: bool) {
    let Ok(panel) = app.get_webview_panel(label) else {
        return;
    };
    let level = if above_menu_bar {
        PanelLevel::MainMenu.value() + LEVELS_ABOVE_MENU_BAR
    } else {
        PanelLevel::Normal.value()
    };
    panel.set_level(level);
}

pub(crate) fn order_panel_front<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    if let Ok(panel) = app.get_webview_panel(label) {
        panel.order_front_regardless();
    }
}

pub(crate) fn order_panel_back<R: tauri::Runtime>(app: &tauri::AppHandle<R>, label: &str) {
    if let Ok(panel) = app.get_webview_panel(label) {
        panel.as_panel().orderBack(None);
    }
}

#[cfg(test)]
mod tests {
    use super::{
        has_hover_key_look, panels_can_become_key, plan_make_island_key, plan_release_real_key,
        swap_hover_key_look, with_panel_key_suppressed, MakeKeyHoverPlan, ReleaseRealKeyPlan,
    };

    #[test]
    fn hover_key_look_tracks_panels_independently() {
        let island = 0x1001;
        let preview = 0x2002;
        assert!(!swap_hover_key_look(island, true));
        assert!(!swap_hover_key_look(preview, true));
        assert!(has_hover_key_look(island));
        assert!(has_hover_key_look(preview));
        assert!(swap_hover_key_look(preview, true));
        assert!(swap_hover_key_look(preview, false));
        assert!(!has_hover_key_look(preview));
        assert!(has_hover_key_look(island));
        assert!(swap_hover_key_look(island, false));
        assert!(!has_hover_key_look(island));
    }

    #[test]
    fn make_island_key_clears_hover_look_first_and_restores_it_after() {
        assert_eq!(
            plan_make_island_key(true),
            MakeKeyHoverPlan { clear_before_make_key: true, restore_after_make_key: true }
        );
        assert_eq!(
            plan_make_island_key(false),
            MakeKeyHoverPlan { clear_before_make_key: false, restore_after_make_key: false }
        );
    }

    #[test]
    fn releasing_collapsed_real_key_reposts_hover_look_only_when_visible_and_hovered() {
        assert_eq!(
            plan_release_real_key(true, true, true),
            ReleaseRealKeyPlan { resign_key: true, repost_hover_become_key: true }
        );
        assert_eq!(
            plan_release_real_key(true, false, true),
            ReleaseRealKeyPlan { resign_key: true, repost_hover_become_key: false }
        );
        assert_eq!(
            plan_release_real_key(true, true, false),
            ReleaseRealKeyPlan { resign_key: true, repost_hover_become_key: false }
        );
        assert_eq!(
            plan_release_real_key(false, true, true),
            ReleaseRealKeyPlan { resign_key: false, repost_hover_become_key: false }
        );
    }

    #[test]
    fn nested_panel_key_suppression_restores_outer_state() {
        assert!(panels_can_become_key());
        with_panel_key_suppressed(|| {
            assert!(!panels_can_become_key());
            with_panel_key_suppressed(|| {
                assert!(!panels_can_become_key());
            });
            assert!(!panels_can_become_key());
        });
        assert!(panels_can_become_key());
    }
}
