use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, OnceLock,
    },
    thread,
    time::{Duration, Instant},
};

use plugin_base::{host_service, ServeError};
use serde_json::Value;
use tauri::{AppHandle, Manager};

use super::plugin_windows_driver::TauriWindowDriver;

#[path = "plugin_windows_hit_test.rs"]
pub(super) mod hit_test;
#[path = "plugin_windows_pointer.rs"]
pub(super) mod pointer;

pub(crate) use fuyu_kernel::plugin_kernel::plugin_windows::{
    encode_query_component, InteractiveRect, PluginWindowInfo, PluginWindowList,
    PluginWindowOpenSpec, WINDOW_PREFIX,
};
pub(super) use fuyu_kernel::plugin_kernel::plugin_windows::{
    closed_payload, window_url_with_options, ControlRequest, CreateWindow, WindowDriver,
    WindowManager, WindowPatch,
};

static MANAGER: OnceLock<WindowManager> = OnceLock::new();
static DRIVER: OnceLock<Arc<dyn WindowDriver>> = OnceLock::new();
static APP: OnceLock<AppHandle> = OnceLock::new();
static EVENT_TX: OnceLock<mpsc::Sender<Value>> = OnceLock::new();
static EXPIRING: AtomicBool = AtomicBool::new(false);
const EXPIRE_EVERY: Duration = Duration::from_secs(1);
const STATUS_TIMEOUT: Duration = Duration::from_secs(3);

pub(super) fn manager() -> &'static WindowManager {
    MANAGER.get_or_init(WindowManager::new)
}

fn driver() -> Result<&'static dyn WindowDriver, ServeError> {
    DRIVER
        .get()
        .map(Arc::as_ref)
        .ok_or_else(|| ServeError::new("failed", "the plugin window backend is not initialized"))
}

pub(super) fn dispatch_window_event(payload: Value) {
    let sender = EVENT_TX.get_or_init(|| {
        let (tx, rx) = mpsc::channel::<Value>();
        let _ = thread::Builder::new().name("plugin-window-events".into()).spawn(move || {
            for event in rx {
                super::notify_window_event(event);
            }
        });
        tx
    });
    let _ = sender.send(payload);
}

pub(crate) fn init(app: &AppHandle) {
    let _ = APP.set(app.clone());
    let _ = DRIVER.set(Arc::new(TauriWindowDriver { app: app.clone() }));
}

pub(crate) fn sync_desktop_layer_enabled(app: &AppHandle, enabled: bool) {
    super::plugin_windows_driver::sync_desktop_layer_enabled(app, enabled);
}

#[cfg(windows)]
pub(crate) fn desktop_layer_windows() -> Vec<(String, bool, bool)> {
    manager()
        .list(None)
        .into_iter()
        .map(|info| (info.label, info.layer == "desktop", info.visible))
        .collect()
}

#[cfg(windows)]
pub(crate) fn visible_desktop_layer_count() -> usize {
    manager()
        .list(None)
        .into_iter()
        .filter(|info| info.layer == "desktop" && info.visible)
        .count()
}

#[cfg(windows)]
pub(crate) fn reattach_desktop_window(app: &AppHandle, label: &str) {
    super::plugin_windows_driver::reattach_desktop_window(app, label);
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct DesktopLayerSyncPlan {
    pub(super) hide_labels: Vec<String>,
    pub(super) show_labels: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LayerVisibilityAction {
    NoChange,
    Hide,
    Show,
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReattachAction {
    Skip,
    ReattachOnly,
    ShowAndReattach,
}

pub(super) fn effective_desktop_window_visible(
    layer: &str,
    logical_visible: bool,
    desktop_layer_enabled: bool,
) -> bool {
    if layer == "desktop" {
        logical_visible && desktop_layer_enabled
    } else {
        logical_visible
    }
}

pub(super) fn should_allow_driver_show(layer: &str, desktop_layer_enabled: bool) -> bool {
    effective_desktop_window_visible(layer, true, desktop_layer_enabled)
}

pub(super) fn should_allow_driver_focus(layer: &str, desktop_layer_enabled: bool) -> bool {
    effective_desktop_window_visible(layer, true, desktop_layer_enabled)
}

pub(super) fn plan_desktop_layer_sync(
    windows: &[PluginWindowInfo],
    desktop_layer_enabled: bool,
) -> DesktopLayerSyncPlan {
    let mut plan = DesktopLayerSyncPlan::default();
    for info in windows {
        if info.layer != "desktop" {
            continue;
        }
        if desktop_layer_enabled {
            if info.visible {
                plan.show_labels.push(info.label.clone());
            }
        } else {
            plan.hide_labels.push(info.label.clone());
        }
    }
    plan
}

pub(super) fn plan_layer_change_visibility(
    prev_layer: &str,
    next_layer: &str,
    logical_visible: bool,
    desktop_layer_enabled: bool,
) -> LayerVisibilityAction {
    if prev_layer == next_layer || !logical_visible {
        return LayerVisibilityAction::NoChange;
    }
    let was_visible = effective_desktop_window_visible(prev_layer, logical_visible, desktop_layer_enabled);
    let now_visible = effective_desktop_window_visible(next_layer, logical_visible, desktop_layer_enabled);
    match (was_visible, now_visible) {
        (true, false) => LayerVisibilityAction::Hide,
        (false, true) => LayerVisibilityAction::Show,
        _ => LayerVisibilityAction::NoChange,
    }
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(super) fn plan_reattach_desktop_window(
    desktop_layer_enabled: bool,
    layer: &str,
    logical_visible: bool,
    native_visible: bool,
    minimized: bool,
) -> ReattachAction {
    if !desktop_layer_enabled || layer != "desktop" || !logical_visible {
        return ReattachAction::Skip;
    }
    if !native_visible || minimized {
        ReattachAction::ShowAndReattach
    } else {
        ReattachAction::ReattachOnly
    }
}

pub(super) fn desktop_window_suppressed(
    layer: &str,
    logical_visible: bool,
    desktop_layer_enabled: bool,
) -> bool {
    layer == "desktop" && logical_visible && !desktop_layer_enabled
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AfterWindowChangeAction {
    None,
    EnsureWatch,
    EnsureVisibleAndWatch,
    EnforceHidden,
    NotifyWatch,
}

pub(super) fn plan_after_window_change(
    prev_was_desktop: bool,
    next_layer: Option<&str>,
    next_logical_visible: bool,
    desktop_layer_enabled: bool,
    recheck_visibility: bool,
) -> AfterWindowChangeAction {
    if next_layer == Some("desktop") {
        if next_logical_visible {
            if desktop_layer_enabled {
                if recheck_visibility {
                    AfterWindowChangeAction::EnsureVisibleAndWatch
                } else {
                    AfterWindowChangeAction::EnsureWatch
                }
            } else {
                AfterWindowChangeAction::EnforceHidden
            }
        } else {
            AfterWindowChangeAction::NotifyWatch
        }
    } else if prev_was_desktop {
        AfterWindowChangeAction::NotifyWatch
    } else {
        AfterWindowChangeAction::None
    }
}

fn after_window_change(
    prev_was_desktop: bool,
    info: Option<&PluginWindowInfo>,
    recheck_visibility: bool,
) {
    let Some(app) = APP.get() else {
        return;
    };
    let next_layer = info.map(|item| item.layer.as_str());
    let next_visible = info.is_some_and(|item| item.visible);
    let desktop_layer_enabled = crate::desktop_widgets::is_desktop_layer_enabled();
    match plan_after_window_change(
        prev_was_desktop,
        next_layer,
        next_visible,
        desktop_layer_enabled,
        recheck_visibility,
    ) {
        AfterWindowChangeAction::None => {}
        AfterWindowChangeAction::EnsureWatch => {
            crate::desktop_widgets::ensure_desktop_layer_watch(app);
        }
        AfterWindowChangeAction::EnsureVisibleAndWatch => {
            if let Some(item) = info {
                super::plugin_windows_driver::ensure_desktop_window_visible(app, &item.label);
            }
            crate::desktop_widgets::ensure_desktop_layer_watch(app);
        }
        AfterWindowChangeAction::EnforceHidden => {
            if let Some(item) = info {
                super::plugin_windows_driver::enforce_desktop_window_hidden(app, &item.label);
            }
            crate::desktop_widgets::notify_desktop_layer_watch();
        }
        AfterWindowChangeAction::NotifyWatch => {
            crate::desktop_widgets::notify_desktop_layer_watch();
        }
    }
}

fn drop_windows(windows: Vec<PluginWindowInfo>) {
    let Some(driver) = DRIVER.get() else { return };
    for info in windows {
        driver.close(&info.label);
        after_window_change(info.layer == "desktop", None, false);
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum ClickableArea {
    WholeWindow,
    Rects(Vec<InteractiveRect>),
    Nothing,
}

pub(super) fn clickable_area(info: &PluginWindowInfo, waiting: Option<InteractiveRect>) -> ClickableArea {
    if !info.click_through && info.interactive_rects.is_empty() {
        return ClickableArea::WholeWindow;
    }
    let own = if info.click_through { &[] } else { info.interactive_rects.as_slice() };
    let rects: Vec<InteractiveRect> = own.iter().copied().chain(waiting).collect();
    if rects.is_empty() { ClickableArea::Nothing } else { ClickableArea::Rects(rects) }
}

#[derive(Debug, Clone, PartialEq)]
pub(super) struct WaitingPlan {
    pub(super) clicks: Option<ClickableArea>,
    pub(super) opacity: f64,
}

pub(super) fn plan_waiting(info: &PluginWindowInfo, waiting: Option<InteractiveRect>, desktop_layer_enabled: bool) -> WaitingPlan {
    WaitingPlan {
        clicks: effective_desktop_window_visible(&info.layer, info.visible, desktop_layer_enabled)
            .then(|| clickable_area(info, waiting)),
        opacity: if waiting.is_some() { hit_test::MAX_OPACITY } else { info.opacity },
    }
}

pub(super) fn set_waiting_area(window: &tauri::WebviewWindow, area: Option<InteractiveRect>) -> Result<(), String> {
    let checked = fuyu_kernel::plugin_kernel::plugin_windows::hit_test::check_interactive_rects(
        "set_plugin_window_waiting",
        area.map(|rect| vec![rect]),
    )
    .map_err(|error| error.message)?;
    let Some(info) = manager().info_by_label(window.label()) else { return Ok(()) };
    let plan = plan_waiting(
        &info,
        checked.and_then(|rects| rects.first().copied()),
        crate::desktop_widgets::is_desktop_layer_enabled(),
    );
    if info.opacity < hit_test::MAX_OPACITY {
        super::plugin_windows_driver::apply_opacity(window, plan.opacity);
    }
    match plan.clicks {
        None => {
            hit_test::remove_target(window.label());
            if info.click_through {
                window.set_ignore_cursor_events(true).map_err(|error| error.to_string())?;
            }
            pointer::recheck(window);
            Ok(())
        }
        Some(ClickableArea::WholeWindow) => Ok(()),
        Some(ClickableArea::Rects(rects)) => {
            hit_test::sync_target(window.app_handle(), window.label(), rects);
            Ok(())
        }
        Some(ClickableArea::Nothing) => {
            hit_test::remove_target(window.label());
            window.set_ignore_cursor_events(true).map_err(|error| error.to_string())?;
            pointer::recheck(window);
            Ok(())
        }
    }
}

fn plugin_states() -> Value {
    super::supervisor()
        .filter(|supervisor| super::ready_generation(supervisor).is_some())
        .and_then(|supervisor| supervisor.call("status", Value::Null, STATUS_TIMEOUT).ok())
        .unwrap_or(Value::Null)
}

fn expire_parked() {
    if !manager().has_parked() || EXPIRING.swap(true, Ordering::SeqCst) {
        return;
    }
    let started = thread::Builder::new().name("plugin-window-expiry".into()).spawn(|| loop {
        thread::sleep(EXPIRE_EVERY);
        let plugins = if manager().needs_plugin_states(Instant::now()) { plugin_states() } else { Value::Null };
        drop_windows(manager().expire(Instant::now(), &plugins));
        if !manager().has_parked() {
            EXPIRING.store(false, Ordering::SeqCst);
            if !manager().has_parked() || EXPIRING.swap(true, Ordering::SeqCst) {
                return;
            }
        }
    });
    if started.is_err() {
        EXPIRING.store(false, Ordering::SeqCst);
    }
}

pub(crate) fn park_all() {
    drop_windows(manager().park(Instant::now()));
    expire_parked();
}

pub(crate) fn host_ready(plugins: &Value) {
    drop_windows(manager().host_ready(Instant::now(), plugins));
}

pub(crate) fn close_all(app: &AppHandle) {
    hit_test::clear_all();
    let tracked = manager().drain_labels();
    for label in tracked {
        #[cfg(target_os = "macos")]
        crate::macos::island_panel::forget_panel(app, &label);
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.destroy();
        }
    }
    for (label, window) in app.webview_windows() {
        if label.starts_with(WINDOW_PREFIX) {
            #[cfg(target_os = "macos")]
            crate::macos::island_panel::forget_panel(app, &label);
            let _ = window.destroy();
        }
    }
}

pub(crate) fn clear() {
    hit_test::clear_all();
    let tracked = manager().drain_labels();
    if let Some(driver) = DRIVER.get() {
        for label in tracked {
            driver.close(&label);
        }
    }
}

pub(crate) fn close_for_widget_instance(instance_id: Option<&str>) -> usize {
    let Some(driver) = DRIVER.get() else {
        return 0;
    };
    let events = manager().close_for_widget_instance(driver.as_ref(), instance_id);
    let count = events.len();
    for event in events {
        dispatch_window_event(event);
    }
    count
}

#[tauri::command]
pub(crate) fn close_widget_plugin_windows(
    window: tauri::WebviewWindow,
    instance_id: Option<String>,
) -> Result<usize, String> {
    let label = window.label();
    if label != crate::settings_window::WINDOW_LABEL && !label.starts_with("desktop-widgets") {
        return Err("This window is not allowed to close widget-owned plugin windows.".to_owned());
    }
    Ok(close_for_widget_instance(instance_id.as_deref()))
}

#[host_service("pluginKernel.windowOpen")]
pub(crate) fn window_open(spec: PluginWindowOpenSpec) -> Result<PluginWindowInfo, ServeError> {
    let prev_was_desktop = manager().layer_of(&spec.plugin_id, &spec.window_id).as_deref() == Some("desktop");
    let opened = manager().open(driver()?, spec);
    expire_parked();
    let mut info = opened?;
    after_window_change(prev_was_desktop, Some(&info), true);
    info.suppressed = desktop_window_suppressed(
        &info.layer,
        info.visible,
        crate::desktop_widgets::is_desktop_layer_enabled(),
    );
    Ok(info)
}

#[host_service("pluginKernel.windowControl")]
#[expect(clippy::too_many_arguments, reason = "IPC parameters for pluginKernel.windowControl")]
pub(crate) fn window_control(
    plugin_id: String,
    window_id: Option<String>,
    action: String,
    title: Option<String>,
    layer: Option<String>,
    width: Option<f64>,
    height: Option<f64>,
    x: Option<f64>,
    y: Option<f64>,
    always_on_top: Option<bool>,
    above_fullscreen: Option<bool>,
    non_activating: Option<bool>,
    frameless: Option<bool>,
    content_protected: Option<bool>,
    opacity: Option<f64>,
    display_id: Option<String>,
    anchor: Option<String>,
    interactive_rects: Option<Vec<InteractiveRect>>,
    resizable: Option<bool>,
    click_through: Option<bool>,
    focusable: Option<bool>,
) -> Result<Option<PluginWindowInfo>, ServeError> {
    let prev_was_desktop = match window_id.as_deref().map(str::trim).filter(|id| !id.is_empty()) {
        Some(wid) => manager().layer_of(&plugin_id, wid).as_deref() == Some("desktop"),
        None => manager().list(Some(&plugin_id)).iter().any(|item| item.layer == "desktop"),
    };
    let recheck_visibility = matches!(action.trim(), "show" | "focus" | "update");
    let (mut info, events) = manager().control(
        driver()?,
        ControlRequest {
            plugin_id,
            window_id,
            action,
            title,
            layer,
            width,
            height,
            x,
            y,
            always_on_top,
            above_fullscreen,
            non_activating,
            frameless,
            content_protected,
            opacity,
            display_id,
            anchor,
            interactive_rects,
            resizable,
            click_through,
            focusable,
        },
    )?;
    expire_parked();
    for event in events {
        dispatch_window_event(event);
    }
    after_window_change(prev_was_desktop, info.as_ref(), recheck_visibility);
    if let Some(item) = info.as_mut() {
        item.suppressed = desktop_window_suppressed(
            &item.layer,
            item.visible,
            crate::desktop_widgets::is_desktop_layer_enabled(),
        );
    }
    Ok(info)
}

#[host_service("pluginKernel.windowClaim")]
pub(crate) fn window_claim(plugin_id: String, revision: String) -> Result<PluginWindowList, ServeError> {
    let (kept, outdated) = manager().claim(driver()?, &plugin_id, &revision, Instant::now());
    drop_windows(outdated);
    Ok(PluginWindowList { windows: with_suppression(kept) })
}

#[host_service("pluginKernel.windowList")]
pub(crate) fn window_list(plugin_id: Option<String>) -> PluginWindowList {
    PluginWindowList { windows: with_suppression(manager().list(plugin_id.as_deref())) }
}

fn with_suppression(mut windows: Vec<PluginWindowInfo>) -> Vec<PluginWindowInfo> {
    let desktop_layer_enabled = crate::desktop_widgets::is_desktop_layer_enabled();
    for item in &mut windows {
        item.suppressed = desktop_window_suppressed(&item.layer, item.visible, desktop_layer_enabled);
    }
    windows
}

#[cfg(test)]
#[path = "plugin_windows_tests.rs"]
mod tests;
