mod placement;

use placement::{fit, place, Rect};
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Mutex, MutexGuard, PoisonError,
};
use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

use crate::{island::screen, plugin_kernel::plugin_windows::encode_query_component, settings_window};

pub const WINDOW_PREFIX: &str = "plugin-try-";
const CLOSED_EVENT: &str = "plugin-try-window-closed";
const WIDTH: f64 = 440.0;
const HEIGHT: f64 = 640.0;
const MIN_WIDTH: f64 = 320.0;
const MIN_HEIGHT: f64 = 360.0;
const MAX_TITLE_CHARS: usize = 120;

static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static CURRENT: Mutex<Option<String>> = Mutex::new(None);

fn current() -> MutexGuard<'static, Option<String>> {
    CURRENT.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn valid_id(id: &str) -> bool {
    id.len() == 64 && id.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

pub(crate) fn window_url(id: &str, theme: &str, title: &str) -> String {
    let theme = if theme == "light" { "light" } else { "dark" };
    format!("index.html?window=plugin-try&id={id}&theme={theme}&title={}", encode_query_component(title))
}

pub(crate) fn clean_title(title: &str) -> String {
    let title: String = title.chars().filter(|c| !c.is_control()).take(MAX_TITLE_CHARS).collect();
    let title = title.trim();
    if title.is_empty() { "Fuyu".to_string() } else { title.to_string() }
}

fn close_current(app: &AppHandle) {
    let label = current().take();
    if let Some(window) = label.and_then(|label| app.get_webview_window(&label)) {
        let _ = window.destroy();
    }
}

fn rect_of(window: &WebviewWindow) -> Option<(Rect, Rect, f64)> {
    let position = screen::window_position(window).ok()?;
    let size = screen::window_size(window).ok()?;
    let monitor = window.current_monitor().ok().flatten()?;
    let (left, top, width, height) = screen::monitor_work_rect(&monitor);
    let parent = Rect { x: f64::from(position.x), y: f64::from(position.y), width: f64::from(size.width), height: f64::from(size.height) };
    let work = Rect { x: f64::from(left), y: f64::from(top), width: f64::from(width), height: f64::from(height) };
    Some((parent, work, screen::monitor_scale(&monitor)))
}

fn open(app: &AppHandle, id: &str, theme: &str, title: &str) -> Result<String, String> {
    if !valid_id(id) {
        return Err("The try package id is not valid.".to_string());
    }
    close_current(app);
    let label = format!("{WINDOW_PREFIX}{}", NEXT_ID.fetch_add(1, Ordering::SeqCst));
    let settings = app.get_webview_window(settings_window::WINDOW_LABEL);
    let geometry = settings.as_ref().and_then(rect_of);
    let (width, height) = geometry.map_or((WIDTH, HEIGHT), |(_, work, scale)| fit((WIDTH, HEIGHT), (MIN_WIDTH, MIN_HEIGHT), work, scale));
    let title = clean_title(title);
    let mut builder = WebviewWindowBuilder::new(app, &label, WebviewUrl::App(window_url(id, theme, &title).into()))
        .title(&title)
        .inner_size(width, height)
        .min_inner_size(MIN_WIDTH, MIN_HEIGHT)
        .resizable(true)
        .focused(true)
        .visible(geometry.is_none());
    if geometry.is_none() {
        builder = builder.center();
    }
    let window = builder.build().map_err(|error| error.to_string())?;
    if let Some((parent, work, _)) = geometry {
        if let Ok(size) = screen::window_size(&window) {
            let (x, y) = place(parent, work, (f64::from(size.width), f64::from(size.height)));
            let _ = screen::set_window_position(&window, PhysicalPosition::new(x, y));
        }
        let _ = window.show();
        let _ = window.set_focus();
    }
    *current() = Some(label.clone());
    let closed_app = app.clone();
    let closed_label = label.clone();
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            {
                let mut open = current();
                if open.as_deref() == Some(closed_label.as_str()) {
                    *open = None;
                }
            }
            let _ = closed_app.emit_to(settings_window::WINDOW_LABEL, CLOSED_EVENT, &closed_label);
        }
    });
    if let Some(settings) = settings {
        let owner = app.clone();
        settings.on_window_event(move |event| {
            if matches!(event, WindowEvent::Destroyed) {
                close_current(&owner);
            }
        });
    }
    Ok(label)
}

#[tauri::command]
pub async fn open_plugin_try_window(app: AppHandle, id: String, theme: String, title: String) -> Result<String, String> {
    open(&app, &id, &theme, &title)
}

#[tauri::command]
pub async fn close_plugin_try_window(app: AppHandle) {
    close_current(&app);
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::plugin_try_window::open_plugin_try_window,
            crate::plugin_try_window::close_plugin_try_window,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests;
