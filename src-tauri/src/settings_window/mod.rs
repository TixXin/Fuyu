mod bounds;
#[cfg(target_os = "macos")]
mod dock_icon;
#[cfg(target_os = "macos")]
mod mac_chrome;
pub(crate) mod open_trace;
mod sizing;

use open_trace::WindowTrace;
pub use sizing::SettingsLayout;
use sizing::Size;
use std::{
    sync::{Mutex, PoisonError},
    thread,
    time::Duration,
};
use tauri::{
    utils::config::WindowConfig, AppHandle, Emitter, Manager, Monitor, PhysicalPosition, Theme,
    WebviewWindow, WebviewWindowBuilder, WindowEvent,
};

pub const WINDOW_LABEL: &str = "settings";
const REOPENED_EVENT: &str = "settings-window-reopened";

const SHOW_FALLBACK_DELAY: Duration = Duration::from_millis(600);
const LAYOUT_RESIZE_DURATION: Duration = Duration::from_millis(240);

static PENDING_TRACE: Mutex<Option<WindowTrace>> = Mutex::new(None);
static ACTIVE_LAYOUT: Mutex<SettingsLayout> = Mutex::new(SettingsLayout::Island);

pub fn open(app: &AppHandle) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let mut trace = WindowTrace::begin(WINDOW_LABEL, "reuse");
        crate::webview_memory::showing(&window);
        let _ = window.unminimize();
        let _ = window.emit_to(WINDOW_LABEL, REOPENED_EVENT, ());
        let shown = reveal(&window);
        trace.mark("show");
        trace.finish(app, None);
        return shown;
    }
    let mut trace = WindowTrace::begin(WINDOW_LABEL, "create");

    let mut config = window_config_for(&app.config().app.windows, cfg!(target_os = "macos"))?;
    #[cfg(target_os = "macos")]
    mac_chrome::apply(&mut config);
    let min = Size {
        width: config.min_width.unwrap_or(0.0),
        height: config.min_height.unwrap_or(0.0),
    };
    let monitors = app.available_monitors().unwrap_or_default();
    let saved = bounds::load(app);
    let layout = saved.and_then(|saved| saved.layout).unwrap_or_default();
    *lock_layout() = layout;
    let saved_screen = saved.and_then(|saved| bounds::screen_of(saved, &monitors));
    let screen = saved_screen.cloned().or_else(|| island_screen(app));
    let screen_size = screen.as_ref().map(logical_work_area);

    let wanted = sizing::wanted_for(layout);
    let size = match screen_size {
        Some(screen_size) => sizing::fit(wanted, min, screen_size),
        None => Size {
            width: wanted.width.max(min.width),
            height: wanted.height.max(min.height),
        },
    };
    config.width = size.width;
    config.height = size.height;

    let window = WebviewWindowBuilder::from_config(app, &config)
        .map_err(|error| error.to_string())?
        .visible(false)
        .build()
        .map_err(|error| error.to_string())?;
    match (saved, saved_screen, screen.as_ref()) {
        (Some(saved), Some(_), _) => {
            let _ = window.set_position(PhysicalPosition::new(saved.x, saved.y));
        }
        (_, _, Some(screen)) => {
            let _ = window.set_position(centered(screen, size));
        }
        _ => {}
    }
    let closing = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::CloseRequested { .. } => bounds::save(&closing, *lock_layout()),
        WindowEvent::Destroyed => {
            crate::webview_memory::forget(WINDOW_LABEL);
            #[cfg(target_os = "macos")]
            dock_icon::hide(closing.app_handle());
        }
        _ => {}
    });
    trace.mark("built");
    *lock_pending() = Some(trace);

    let app = app.clone();
    thread::spawn(move || {
        thread::sleep(SHOW_FALLBACK_DELAY);
        if !window.is_visible().unwrap_or(true) {
            reveal_traced(&app, &window, "fallback")
                .unwrap_or_else(|error| eprintln!("could not show the settings window: {error}"));
        }
    });
    Ok(())
}

fn lock_pending() -> std::sync::MutexGuard<'static, Option<WindowTrace>> {
    PENDING_TRACE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn window_config_for(windows: &[WindowConfig], is_macos: bool) -> Result<WindowConfig, String> {
    let mut config = windows
        .iter()
        .find(|window| window.label == WINDOW_LABEL)
        .ok_or_else(|| "Settings window config was not found.".to_string())?
        .clone();
    config.theme = is_macos.then_some(Theme::Dark);
    Ok(config)
}

fn lock_layout() -> std::sync::MutexGuard<'static, SettingsLayout> {
    ACTIVE_LAYOUT.lock().unwrap_or_else(PoisonError::into_inner)
}

fn reveal_traced(app: &AppHandle, window: &WebviewWindow, via: &str) -> Result<(), String> {
    let mut trace = lock_pending().take();
    if let Some(trace) = trace.as_mut() {
        trace.mark("ready");
    }
    let shown = reveal(window);
    if let Some(mut trace) = trace {
        trace.mark("show");
        trace.finish(app, Some(via));
    }
    shown
}

pub(crate) fn island_screen(app: &AppHandle) -> Option<Monitor> {
    app.get_webview_window(crate::island::WINDOW_LABEL)
        .and_then(|island| island.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
}

fn logical_work_area(monitor: &Monitor) -> Size {
    let area = monitor.work_area().size;
    Size {
        width: f64::from(area.width) / monitor.scale_factor(),
        height: f64::from(area.height) / monitor.scale_factor(),
    }
}

fn centered(monitor: &Monitor, size: Size) -> PhysicalPosition<i32> {
    let area = monitor.work_area();
    let scale = monitor.scale_factor();
    let offset = |available: u32, length: f64| {
        ((f64::from(available) - length * scale) / 2.0).max(0.0) as i32
    };
    PhysicalPosition::new(
        area.position.x + offset(area.size.width, size.width),
        area.position.y + offset(area.size.height, size.height),
    )
}

pub fn remember_bounds(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        bounds::save(&window, *lock_layout());
    }
}

#[tauri::command]
pub fn quit_island(app: AppHandle) {
    remember_bounds(&app);
    app.exit(0);
}

fn reveal(window: &WebviewWindow) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    dock_icon::show(window.app_handle());
    crate::webview_memory::showing(window);
    window.show().map_err(|error| error.to_string())?;
    window.set_focus().map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn open_settings_window(app: AppHandle) -> Result<(), String> {
    open(&app)
}

#[tauri::command]
pub async fn show_settings_window(app: AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window(WINDOW_LABEL)
        .ok_or_else(|| "Settings window was not found.".to_string())?;
    reveal_traced(&app, &window, "frontend")
}

#[tauri::command]
pub async fn set_settings_window_layout(
    app: AppHandle,
    layout: SettingsLayout,
    animate: bool,
) -> Result<(), String> {
    *lock_layout() = layout;
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        return Ok(());
    };
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|entry| entry.label == WINDOW_LABEL);
    let min_width = config.and_then(|entry| entry.min_width).unwrap_or(580.0);
    let min_height = config.and_then(|entry| entry.min_height).unwrap_or(420.0);
    let wanted = sizing::wanted_for(layout);
    let duration = if animate {
        LAYOUT_RESIZE_DURATION
    } else {
        Duration::ZERO
    };
    crate::platform::window_frame::resize_to_logical(
        &window,
        wanted.width,
        wanted.height,
        min_width,
        min_height,
        sizing::SCREEN_MARGIN,
        duration,
    )
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::settings_window::open_settings_window,
            crate::settings_window::show_settings_window,
            crate::settings_window::set_settings_window_layout,
            crate::settings_window::quit_island,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use super::bounds::{parse, title_bar_on_screen};
    use super::{window_config_for, SettingsLayout, WINDOW_LABEL};
    use tauri::{Config, Theme};

    #[test]
    fn a_saved_place_on_a_screen_is_reused() {
        let screens = [(0, 0, 1920, 1040), (1920, 0, 2560, 1400)];
        assert!(title_bar_on_screen(100, 80, &screens));
        assert!(title_bar_on_screen(2400, 200, &screens));
    }

    #[test]
    fn a_saved_place_off_every_screen_is_dropped() {
        let screens = [(0, 0, 1920, 1040)];
        assert!(!title_bar_on_screen(2400, 200, &screens));
        assert!(!title_bar_on_screen(1850, 200, &screens));
        assert!(!title_bar_on_screen(100, 1030, &screens));
        assert!(!title_bar_on_screen(-32000, -32000, &screens));
    }

    #[test]
    fn saved_bounds_accept_legacy_files_without_layout_and_keep_layout_when_present() {
        let legacy = parse(r#"{"x":100,"y":80,"width":1080.0,"height":860.0}"#);
        assert_eq!(legacy.and_then(|bounds| bounds.layout), None);
        let classic = parse(r#"{"x":100,"y":80,"width":1080.0,"height":860.0,"layout":"classic"}"#);
        assert_eq!(
            classic.and_then(|bounds| bounds.layout),
            Some(SettingsLayout::Classic)
        );
        let island = parse(r#"{"x":226,"y":440,"width":1255.0,"height":1193.0,"layout":"island"}"#);
        assert_eq!(
            island.and_then(|bounds| bounds.layout),
            Some(SettingsLayout::Island)
        );
    }

    #[test]
    fn windows_settings_config_clears_webview_theme_while_macos_keeps_dark() {
        let config: Config =
            serde_json::from_str(include_str!("../../tauri.conf.json")).unwrap();
        for window in config
            .app
            .windows
            .iter()
            .filter(|window| window.label != WINDOW_LABEL)
        {
            assert_eq!(
                window.theme, None,
                "window {} must not force a WebView2 theme",
                window.label
            );
        }
        let windows_settings = window_config_for(&config.app.windows, false).unwrap();
        assert_eq!(windows_settings.theme, None);
        assert!(windows_settings.background_color.is_some());

        let macos_settings = window_config_for(&config.app.windows, true).unwrap();
        assert_eq!(macos_settings.theme, Some(Theme::Dark));
    }
}
