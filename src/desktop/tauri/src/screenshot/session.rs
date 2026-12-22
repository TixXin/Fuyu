use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Arc, Condvar, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

use super::capture::FrameBytes;
use super::targets::{self, LocalTarget, Target};
use crate::island::screen;

pub(crate) const WINDOW_PREFIX: &str = "screenshot-";
const SESSION_EVENT: &str = "screenshot-session";
const CAPTURE_SETTLE: Duration = Duration::from_millis(80);
const CAPTURE_WAIT: Duration = Duration::from_secs(5);
const REBUILD_WAIT: Duration = Duration::from_millis(500);
const REPLAY_WITHIN: Duration = Duration::from_millis(250);
const REPLAY_AFTER_CANCEL: Duration = Duration::from_secs(1);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) enum Mode {
    Region,
    Copy,
    Text,
    Translate,
    Long,
    Fullscreen,
    Record,
    Last,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct OverlaySession {
    id: u64,
    mode: Mode,
    width: u32,
    height: u32,
    under_pointer: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PixelRect {
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

struct Frame {
    label: String,
    origin: (i32, i32),
    width: u32,
    height: u32,
    scale: f64,
    rgba: Arc<FrameBytes>,
}

struct Session {
    id: u64,
    mode: Mode,
    frames: Vec<Frame>,
    pointer_label: String,
    targets: Vec<Target>,
    native_windows: Vec<(u32, u64)>,
    captured: bool,
    shown: Vec<String>,
}

static SESSION: Mutex<Option<Session>> = Mutex::new(None);
static CAPTURED: Condvar = Condvar::new();
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
static CANCELLED: AtomicU64 = AtomicU64::new(0);
static STARTING: AtomicBool = AtomicBool::new(false);
static ISLAND_KEPT_OPEN: AtomicBool = AtomicBool::new(false);
static PLACED: Mutex<Vec<(String, Placement)>> = Mutex::new(Vec::new());
static DROPPED: Mutex<Option<(Instant, Mode)>> = Mutex::new(None);

pub(super) type Placement = (i32, i32, u32, u32, u64);

fn dropped() -> std::sync::MutexGuard<'static, Option<(Instant, Mode)>> {
    DROPPED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn replayable(dropped: Option<(Instant, Mode)>, now: Instant, within: Duration) -> Option<Mode> {
    dropped.filter(|(at, _)| now.saturating_duration_since(*at) <= within).map(|(_, mode)| mode)
}

fn session() -> std::sync::MutexGuard<'static, Option<Session>> {
    SESSION.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(crate) fn start(app: &AppHandle, mode: Mode) {
    if session().is_some() {
        super::timing::since_last("start-ignored session-open");
        *dropped() = Some((Instant::now(), mode));
        return;
    }
    *dropped() = None;
    if STARTING.swap(true, Ordering::SeqCst) {
        super::timing::since_last("start-ignored starting");
        *dropped() = Some((Instant::now(), mode));
        return;
    }
    let app = app.clone();
    let pressed = super::timing::now();
    let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
    watch_early_escape(&app, id);
    thread::spawn(move || {
        let opened = open(&app, id, mode, pressed);
        if let Err(error) = &opened {
            eprintln!("screenshot failed: {error}");
            crate::clipboard_history::refocus_popup(&app);
            release_island(&app);
        }
        STARTING.store(false, Ordering::SeqCst);
        if opened.is_ok() && session().is_none() {
            replay_dropped(&app, REPLAY_AFTER_CANCEL);
        }
    });
}

fn replay_dropped(app: &AppHandle, within: Duration) {
    if let Some(mode) = replayable(dropped().take(), Instant::now(), within) {
        super::timing::since_last("start-replayed");
        start(app, mode);
    }
}

fn watch_early_escape(app: &AppHandle, id: u64) {
    super::early_escape::watch(app, id);
}

pub(super) fn cancel_early(app: &AppHandle, id: u64) {
    let open = {
        let guard = session();
        CANCELLED.store(id, Ordering::SeqCst);
        guard.as_ref().is_some_and(|session| session.id == id)
    };
    if open {
        end_if(app, id);
    }
}

pub(super) fn is_over(id: u64) -> bool {
    match session().as_ref() {
        Some(session) => session.id != id,
        None => !STARTING.load(Ordering::SeqCst),
    }
}

fn label(index: usize) -> String {
    format!("{WINDOW_PREFIX}{index}")
}

fn open(app: &AppHandle, id: u64, mode: Mode, pressed: Option<Instant>) -> Result<(), String> {
    super::timing::opening();
    super::timing::finished("opening", pressed);
    super::source::remember();
    super::capture::ensure_access()?;
    let island_shown = hold_island(app);
    let hints_hidden = crate::island::hide_transient_hints(app);
    if crate::clipboard_history::show_popup_in_screenshot(app) || hints_hidden || island_shown {
        thread::sleep(CAPTURE_SETTLE);
    }
    let monitors = app.available_monitors().map_err(|error| error.to_string())?;
    if monitors.is_empty() {
        return Err("no monitor is connected".to_string());
    }
    let pointer = screen::cursor_position().map(|(x, y)| (x.round() as i32, y.round() as i32));
    let pointer_index = monitors.iter().position(|monitor| pointer.is_some_and(|point| contains(monitor, point))).unwrap_or(0);
    let frames: Vec<Frame> = monitors.iter().enumerate().map(|(index, monitor)| grabbed(index, super::capture::planned(monitor))).collect();
    let cancelled = {
        let mut guard = session();
        *guard = Some(Session { id, mode, frames, pointer_label: label(pointer_index), targets: Vec::new(), native_windows: Vec::new(), captured: false, shown: Vec::new() });
        CANCELLED.load(Ordering::SeqCst) == id
    };
    if cancelled {
        end_if(app, id);
        return Ok(());
    }

    let placed = thread::scope(|scope| {
        let app_ref = app;
        let monitors_ref = &monitors;
        scope.spawn(move || {
            super::timing::opened("grab-start");
            let batch = super::capture::start(monitors_ref);
            let batch = &batch;
            let grabs: Vec<Option<super::capture::Grab>> = thread::scope(|inner| {
                let shots: Vec<_> = monitors_ref
                    .iter()
                    .enumerate()
                    .map(|(index, monitor)| {
                        inner.spawn(move || {
                            let grab = batch.monitor(index, monitor);
                            super::timing::opened(&format!("grabbed {} {}", label(index), if grab.is_some() { "ok" } else { "failed" }));
                            grab
                        })
                    })
                    .collect();
                shots.into_iter().map(|shot| shot.join().ok().flatten()).collect()
            });
            finish_grabs(app_ref, id, grabs);
        });
        scope.spawn(move || {
            let (window_targets, window_handles, native_windows) = targets::windows_on_screen(app_ref);
            finish_targets(app_ref, id, window_targets, native_windows);
            targets::read_controls(app_ref, id, window_handles);
        });
        place_windows(app, &monitors)
    });
    if let Err(error) = placed {
        end_if(app, id);
        return Err(error);
    }
    sync_overlays_after_place(app, id);
    Ok(())
}

fn sync_overlays_after_place(app: &AppHandle, id: u64) {
    let state = {
        let guard = session();
        guard
            .as_ref()
            .filter(|session| session.id == id)
            .map(|session| (session.captured, session.frames.iter().map(|frame| frame.label.clone()).collect::<Vec<_>>()))
    };
    let Some((captured, keep)) = state else {
        if session().is_none() {
            for (name, window) in app.webview_windows() {
                if name.starts_with(WINDOW_PREFIX) {
                    super::capture::close_overlay(app, window);
                }
            }
        }
        return;
    };
    for (name, window) in app.webview_windows() {
        if !name.starts_with(WINDOW_PREFIX) {
            continue;
        }
        if keep.contains(&name) {
            crate::webview_memory::showing(&window);
        } else {
            super::capture::close_overlay(app, window);
        }
    }
    hold_overlays(app, !captured);
    announce(app, id);
}

fn grabbed(index: usize, grab: super::capture::Grab) -> Frame {
    Frame { label: label(index), origin: grab.origin, width: grab.width, height: grab.height, scale: grab.scale, rgba: Arc::new(grab.rgba) }
}

fn announce(app: &AppHandle, id: u64) {
    let announcements: Vec<(String, OverlaySession)> = match session().as_ref() {
        Some(session) if session.id == id => session
            .frames
            .iter()
            .map(|frame| (frame.label.clone(), overlay_session(id, session.mode, frame, &session.pointer_label)))
            .collect(),
        _ => return,
    };
    for (label, announcement) in announcements {
        let _ = app.emit_to(label.as_str(), SESSION_EVENT, announcement);
    }
}

fn hold_overlays(app: &AppHandle, held: bool) {
    for (name, window) in app.webview_windows() {
        if name.starts_with(WINDOW_PREFIX) {
            let _ = window.set_ignore_cursor_events(held);
        }
    }
}

fn finish_grabs(app: &AppHandle, id: u64, grabs: Vec<Option<super::capture::Grab>>) {
    let mut resized = false;
    let mut failed = Vec::new();
    let (shown, pointer_label) = {
        let mut guard = session();
        let Some(session) = guard.as_mut().filter(|session| session.id == id) else {
            return;
        };
        for (index, grab) in grabs.into_iter().enumerate() {
            let Some(planned) = session.frames.iter_mut().find(|frame| frame.label == label(index)) else {
                continue;
            };
            match grab {
                Some(grab) => {
                    resized |= (grab.width, grab.height) != (planned.width, planned.height);
                    *planned = grabbed(index, grab);
                }
                None => failed.push(planned.label.clone()),
            }
        }
        session.frames.retain(|frame| !failed.contains(&frame.label));
        if session.frames.is_empty() {
            drop(guard);
            eprintln!("screenshot failed: no monitor could be captured");
            end(app);
            return;
        }
        if failed.contains(&session.pointer_label) {
            session.pointer_label = session.frames[0].label.clone();
            resized = true;
        }
        session.captured = true;
        CAPTURED.notify_all();
        super::timing::opened("captured");
        (session.shown.clone(), session.pointer_label.clone())
    };
    for label in &failed {
        eprintln!("screenshot: {label} could not be captured, so that screen gets no selection window");
        if let Some(window) = app.get_webview_window(label) {
            super::capture::close_overlay(app, window);
        }
    }
    hold_overlays(app, false);
    if resized {
        announce(app, id);
    }
    for label in &shown {
        if let Some(window) = app.get_webview_window(label) {
            show_overlay(&window, label == &pointer_label);
            super::timing::shown();
            if label == &pointer_label {
                focus_overlay(&window, id);
            }
        }
    }
}

fn finish_targets(app: &AppHandle, id: u64, window_targets: Vec<Target>, native_windows: Vec<(u32, u64)>) {
    let found = window_targets.len();
    {
        let mut guard = session();
        let Some(session) = guard.as_mut().filter(|session| session.id == id) else {
            return;
        };
        session.targets = window_targets;
        session.native_windows = native_windows;
    }
    super::timing::opened(&format!("targets {found}"));
    for (name, _) in app.webview_windows().into_iter().filter(|(name, _)| name.starts_with(WINDOW_PREFIX)) {
        let _ = app.emit_to(name.as_str(), targets::TARGETS_EVENT, id);
    }
}

pub(crate) fn wait_for_capture() {
    let deadline = Instant::now() + CAPTURE_WAIT;
    let mut guard = session();
    while guard.as_ref().is_some_and(|session| !session.captured) {
        let Some(left) = deadline.checked_duration_since(Instant::now()) else {
            return;
        };
        guard = CAPTURED.wait_timeout(guard, left).unwrap_or_else(std::sync::PoisonError::into_inner).0;
    }
}

fn overlay_session(id: u64, mode: Mode, frame: &Frame, pointer_label: &str) -> OverlaySession {
    OverlaySession { id, mode, width: frame.width, height: frame.height, under_pointer: frame.label == pointer_label }
}

fn contains(monitor: &Monitor, (x, y): (i32, i32)) -> bool {
    let (position, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
    let (right, bottom) = (position.x + size.width as i32, position.y + size.height as i32);
    (position.x..right).contains(&x) && (position.y..bottom).contains(&y)
}

fn placement(monitor: &Monitor) -> Placement {
    let (origin, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
    (origin.x, origin.y, size.width, size.height, monitor.scale_factor().to_bits())
}

fn placed() -> std::sync::MutexGuard<'static, Vec<(String, Placement)>> {
    PLACED.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

pub(super) fn reusable(parks: bool, placed: &[(String, Placement)], label: &str, wanted: Placement) -> bool {
    parks && placed.iter().any(|(name, at)| name == label && *at == wanted)
}

fn rebuild_if_moved(app: &AppHandle, label: &str, wanted: Placement) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    if reusable(super::capture::PARKS_OVERLAYS, &placed(), label, wanted) {
        return;
    }
    super::capture::close_overlay(app, window);
    let deadline = Instant::now() + REBUILD_WAIT;
    while app.get_webview_window(label).is_some() && Instant::now() < deadline {
        thread::sleep(Duration::from_millis(10));
    }
    super::timing::opened(&format!("rebuilt {label}"));
}

fn place_windows(app: &AppHandle, monitors: &[Monitor]) -> Result<(), String> {
    for (index, monitor) in monitors.iter().enumerate() {
        let (name, wanted) = (label(index), placement(monitor));
        rebuild_if_moved(app, &name, wanted);
        let window = overlay_window(app, &name, monitor)?;
        screen::set_window_size(&window, screen::monitor_size(monitor))?;
        screen::set_window_position(&window, screen::monitor_origin(monitor))?;
        let mut placed = placed();
        placed.retain(|(placed_name, _)| placed_name != &name);
        placed.push((name, wanted));
    }
    super::timing::opened("placed");
    for (name, window) in app.webview_windows() {
        let index = name.strip_prefix(WINDOW_PREFIX).and_then(|index| index.parse::<usize>().ok());
        if index.is_some_and(|index| index >= monitors.len()) {
            super::capture::close_overlay(app, window);
        }
    }
    Ok(())
}

static BUILDING: Mutex<()> = Mutex::new(());

pub(crate) fn building() -> std::sync::MutexGuard<'static, ()> {
    BUILDING.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn overlay_window(app: &AppHandle, label: &str, monitor: &Monitor) -> Result<WebviewWindow, String> {
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    let _building = building();
    if let Some(window) = app.get_webview_window(label) {
        return Ok(window);
    }
    let builder = WebviewWindowBuilder::new(app, label, WebviewUrl::App("index.html?window=screenshot".into()))
        .title("Fuyu")
        .transparent(true)
        .decorations(false)
        .resizable(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .shadow(false)
        .focused(false)
        .accept_first_mouse(true)
        .visible(false);
    let window = awake_while_hidden(at_monitor(builder, monitor)).build().map_err(|error| error.to_string())?;
    super::capture::prepare_overlay(app, &window);
    crate::webview_memory::hidden(&window);
    Ok(window)
}

#[cfg(target_os = "macos")]
fn at_monitor<'a>(builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>, monitor: &Monitor) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    let (origin, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
    builder.inner_size(f64::from(size.width), f64::from(size.height)).position(f64::from(origin.x), f64::from(origin.y))
}

#[cfg(not(target_os = "macos"))]
fn at_monitor<'a>(builder: WebviewWindowBuilder<'a, tauri::Wry, AppHandle>, _monitor: &Monitor) -> WebviewWindowBuilder<'a, tauri::Wry, AppHandle> {
    builder
}

#[cfg(target_os = "macos")]
fn awake_while_hidden(builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    builder.background_throttling(tauri::utils::config::BackgroundThrottlingPolicy::Disabled)
}

#[cfg(not(target_os = "macos"))]
fn awake_while_hidden(builder: WebviewWindowBuilder<'_, tauri::Wry, AppHandle>) -> WebviewWindowBuilder<'_, tauri::Wry, AppHandle> {
    builder
}

pub(crate) fn current(label: &str) -> Option<OverlaySession> {
    let guard = session();
    let session = guard.as_ref()?;
    let frame = session.frames.iter().find(|frame| frame.label == label)?;
    Some(overlay_session(session.id, session.mode, frame, &session.pointer_label))
}

pub(crate) fn targets_for(label: &str) -> Vec<LocalTarget> {
    let guard = session();
    let Some(session) = guard.as_ref() else {
        return Vec::new();
    };
    let local = session
        .frames
        .iter()
        .find(|frame| frame.label == label)
        .map(|frame| targets::localize(&session.targets, frame.origin, (frame.width, frame.height), frame.scale))
        .unwrap_or_default();
    super::timing::opened(&format!("targets-read {label} {}", local.len()));
    local
}

pub(super) fn add_targets(id: u64, more: Vec<Target>) -> Option<Vec<String>> {
    let mut guard = session();
    let session = guard.as_mut().filter(|session| session.id == id)?;
    session.targets.extend(more);
    Some(session.frames.iter().map(|frame| frame.label.clone()).collect())
}

pub(super) const FRAME_PART_BYTES: usize = 8 << 20;

pub(super) fn frame_part(rgba: &[u8], part: usize) -> Vec<u8> {
    rgba.chunks(FRAME_PART_BYTES).nth(part).map(<[u8]>::to_vec).unwrap_or_default()
}

pub(crate) fn frame_with_meta(label: &str) -> Option<(u64, u32, u32, Arc<FrameBytes>)> {
    let guard = session();
    let session = guard.as_ref()?;
    let frame = session.frames.iter().find(|frame| frame.label == label && !frame.rgba.is_empty())?;
    Some((session.id, frame.width, frame.height, Arc::clone(&frame.rgba)))
}

pub(crate) fn overlay_ready(window: &WebviewWindow, id: u64) {
    let (show, focus) = match session().as_mut() {
        Some(session) if session.id == id => {
            let label = window.label().to_string();
            if !session.shown.contains(&label) {
                session.shown.push(label.clone());
            }
            (session.captured, session.captured && session.pointer_label == label)
        }
        _ => {
            super::timing::opened(&format!("ready-ignored {}", window.label()));
            return;
        }
    };
    super::timing::opened(&format!("ready {}", window.label()));
    if show {
        show_overlay(window, focus);
        super::timing::shown();
        if focus {
            focus_overlay(window, id);
        }
    }
}

#[cfg(target_os = "macos")]
fn focus_overlay(window: &WebviewWindow, _id: u64) {
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        if !crate::macos::island_panel::make_panel_key(&app, &label) {
            let _ = target.set_focus();
        }
        let webview: &tauri::Webview = target.as_ref();
        let _ = webview.set_focus();
        let key = crate::macos::island_panel::is_panel_key(&app, &label);
        super::timing::opened(&format!("focused {label} {}", if key { "key" } else { "not-key" }));
    });
}

#[cfg(target_os = "macos")]
fn show_overlay(window: &WebviewWindow, takes_key: bool) {
    if takes_key {
        let _ = window.show();
        return;
    }
    let (app, label) = (window.app_handle().clone(), window.label().to_string());
    let target = window.clone();
    let _ = window.run_on_main_thread(move || {
        if !crate::macos::island_panel::show_panel_without_key(&app, &label) {
            let _ = target.show();
        }
    });
}

#[cfg(not(target_os = "macos"))]
fn show_overlay(window: &WebviewWindow, _takes_key: bool) {
    let _ = window.show();
}

#[cfg(target_os = "macos")]
fn log_key_at_end(app: &AppHandle, labels: Vec<String>) {
    if super::timing::now().is_none() {
        return;
    }
    let handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let key = labels.iter().find(|label| crate::macos::island_panel::is_panel_key(&handle, label));
        super::timing::opened(&format!("key-at-end {}", key.map_or("none", String::as_str)));
    });
}

#[cfg(not(target_os = "macos"))]
fn log_key_at_end(_app: &AppHandle, _labels: Vec<String>) {}

#[cfg(not(target_os = "macos"))]
fn focus_overlay(window: &WebviewWindow, _id: u64) {
    let _ = window.set_focus();
    super::capture::take_foreground(window);
    let webview: &tauri::Webview = window.as_ref();
    let _ = webview.set_focus();
}

#[cfg(target_os = "macos")]
pub(crate) fn hand_key_to_pointer(from: &WebviewWindow) {
    let (app, from) = (from.app_handle(), from.label());
    let Some(pointer) = screen::cursor_position().map(|(x, y)| (x.round() as i32, y.round() as i32)) else {
        return;
    };
    let Ok(monitors) = app.available_monitors() else {
        return;
    };
    let Some(index) = monitors.iter().position(|monitor| contains(monitor, pointer)) else {
        return;
    };
    let to = label(index);
    let id = session().as_ref().filter(|session| session.captured && to != from && session.shown.contains(&to)).map(|session| session.id);
    let (Some(id), Some(window)) = (id, app.get_webview_window(&to)) else {
        return;
    };
    super::timing::opened(&format!("key-to-pointer {to}"));
    focus_overlay(&window, id);
}

pub(crate) fn origin(label: &str) -> Option<(i32, i32)> {
    session().as_ref()?.frames.iter().find(|frame| frame.label == label).map(|frame| frame.origin)
}

pub(crate) fn scale(label: &str) -> Option<f64> {
    session().as_ref()?.frames.iter().find(|frame| frame.label == label).map(|frame| frame.scale)
}

pub(crate) fn native_window(window_index: u32) -> Option<u64> {
    session()
        .as_ref()?
        .native_windows
        .iter()
        .find(|(index, _)| *index == window_index)
        .map(|(_, native)| *native)
}

pub(crate) fn global_point(label: &str, left: u32, top: u32) -> Option<(i32, i32)> {
    let guard = session();
    let frame = guard.as_ref()?.frames.iter().find(|frame| frame.label == label)?;
    Some(offset(frame.origin, (left, top), frame.scale))
}

pub(crate) fn offset(origin: (i32, i32), (left, top): (u32, u32), scale: f64) -> (i32, i32) {
    let units = |pixels: u32| if scale == 1.0 { pixels } else { (f64::from(pixels) / scale).round() as u32 };
    (origin.0.saturating_add_unsigned(units(left)), origin.1.saturating_add_unsigned(units(top)))
}

pub(crate) fn selection(label: &str, rect: PixelRect) -> Option<(u32, u32, Vec<u8>)> {
    let guard = session();
    let frame = guard.as_ref()?.frames.iter().find(|frame| frame.label == label)?;
    crop(&frame.rgba, frame.width, frame.height, rect)
}

pub(crate) fn crop(rgba: &[u8], width: u32, height: u32, rect: PixelRect) -> Option<(u32, u32, Vec<u8>)> {
    let right = rect.x.saturating_add(rect.width).min(width);
    let bottom = rect.y.saturating_add(rect.height).min(height);
    if rect.x >= right || rect.y >= bottom || rgba.len() < width as usize * height as usize * 4 {
        return None;
    }
    let (cut_width, cut_height) = (right - rect.x, bottom - rect.y);
    let row = width as usize * 4;
    let mut out = Vec::with_capacity(cut_width as usize * cut_height as usize * 4);
    for y in rect.y..bottom {
        let start = y as usize * row + rect.x as usize * 4;
        out.extend_from_slice(&rgba[start..start + cut_width as usize * 4]);
    }
    Some((cut_width, cut_height, out))
}

pub(crate) fn id() -> Option<u64> {
    session().as_ref().map(|session| session.id)
}

fn take(id: u64) -> Option<Session> {
    session().take_if(|session| session.id == id)
}

pub(super) fn end_unless_long(app: &AppHandle, id: u64) {
    let closed = super::long::unless_running(|| take(id)).flatten();
    if closed.is_some() {
        finish(app, closed);
    }
}

pub(crate) fn end_if(app: &AppHandle, id: u64) {
    let closed = take(id);
    if closed.is_some() {
        finish(app, closed);
    }
}

pub(crate) fn end(app: &AppHandle) {
    let closed = session().take();
    finish(app, closed);
}

fn finish(app: &AppHandle, closed: Option<Session>) {
    let ended = closed.is_some();
    CAPTURED.notify_all();
    if let Some(closed) = closed {
        log_key_at_end(app, closed.frames.into_iter().map(|frame| frame.label).collect());
    }
    let overlays = app.webview_windows().into_iter().filter(|(name, _)| name.starts_with(WINDOW_PREFIX)).map(|(_, window)| window).collect();
    super::capture::finish_overlays(app, overlays);
    if ended {
        crate::clipboard_history::refocus_popup(app);
    }
    release_island(app);
    if ended {
        replay_dropped(app, REPLAY_WITHIN);
    } else {
        dropped().take();
    }
}

pub(crate) fn discard_parked(app: &AppHandle) {
    if session().is_some() || STARTING.load(Ordering::SeqCst) {
        return;
    }
    for (name, window) in app.webview_windows() {
        if name.starts_with(WINDOW_PREFIX) {
            super::capture::close_overlay(app, window);
        }
    }
    placed().clear();
}

pub(crate) fn keeps_island_open() -> bool {
    ISLAND_KEPT_OPEN.load(Ordering::SeqCst)
}

fn hold_island(app: &AppHandle) -> bool {
    let in_front = crate::island::focus::island_is_foreground(app.clone()).unwrap_or(false);
    ISLAND_KEPT_OPEN.store(in_front, Ordering::SeqCst);
    crate::island::glass::show_in_screenshots(true)
}

fn release_island(app: &AppHandle) {
    crate::island::glass::show_in_screenshots(false);
    if !ISLAND_KEPT_OPEN.swap(false, Ordering::SeqCst) {
        return;
    }
    let other_focused = app.webview_windows().into_iter().any(|(label, window)| {
        label != crate::island::WINDOW_LABEL && !label.starts_with(WINDOW_PREFIX) && window.is_focused().unwrap_or(false)
    });
    if other_focused {
        return;
    }
    if let Ok(window) = crate::island::main_window(app) {
        crate::island::focus::focus_island_for_shortcut(&window);
    }
}
