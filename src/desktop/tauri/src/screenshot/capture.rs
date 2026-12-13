use std::{
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use tauri::{AppHandle, Emitter, Monitor, WebviewWindow};

use crate::win32;

const WGC_WAIT: Duration = Duration::from_millis(800);
const ENDED_EVENT: &str = "screenshot-ended";
const KEEP_PARKED: Duration = Duration::from_secs(3 * 60);
pub(super) const PARKS_OVERLAYS: bool = true;

static PARKED: AtomicU64 = AtomicU64::new(0);

pub(super) type FrameBytes = Vec<u8>;

pub(super) struct Grab {
    pub(super) origin: (i32, i32),
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) scale: f64,
    pub(super) rgba: FrameBytes,
}

struct HdrStreamSlot {
    rect: (i32, i32, u32, u32),
    stream: Option<win32::graphics_capture::HdrAreaStream>,
}

pub(super) struct AreaCapture {
    rect: (i32, i32, u32, u32),
    slices: Vec<super::hdr::MonitorHdrSlice>,
    streams: Vec<HdrStreamSlot>,
}

impl AreaCapture {
    pub(super) fn open((x, y, width, height): (i32, i32, u32, u32), _scale: f64) -> Self {
        let rect = (x, y, width, height);
        let slices = win32::display_config::monitors_in_rect(x, y, width, height);
        let streams = super::hdr::hdr_slices_in_area(rect, &slices)
            .into_iter()
            .map(|slice| HdrStreamSlot {
                rect: slice.rect,
                stream: win32::graphics_capture::HdrAreaStream::open(slice.rect),
            })
            .collect();
        Self { rect, slices, streams }
    }

    pub(super) fn grab(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        let (_, _, width, height) = self.rect;
        let streams = &mut self.streams;
        super::hdr::capture_area(
            self.rect,
            &self.slices,
            |(rx, ry, rw, rh)| win32::screen_capture::capture(rx, ry, rw, rh),
            |rect, scale| {
                if let Some(slot) = streams.iter_mut().find(|slot| slot.rect == rect) {
                    if let Some(rgba) = slot.stream.as_mut().and_then(|stream| stream.grab(scale, WGC_WAIT)) {
                        return Some(rgba);
                    }
                    slot.stream = None;
                }
                win32::graphics_capture::grab_screen_hdr(rect, scale, WGC_WAIT)
            },
        )
        .map(|rgba| (width, height, rgba))
    }
}

pub(super) fn prewarm() {}

pub(super) fn ensure_access() -> Result<(), String> {
    Ok(())
}

pub(super) fn planned(monitor: &Monitor) -> Grab {
    let (position, size) = (monitor.position(), monitor.size());
    Grab { origin: (position.x, position.y), width: size.width, height: size.height, scale: 1.0, rgba: Vec::new() }
}

pub(super) struct Batch;

pub(super) fn start(_monitors: &[Monitor]) -> Batch {
    Batch
}

impl Batch {
    pub(super) fn monitor(&self, _index: usize, monitor: &Monitor) -> Option<Grab> {
        self::monitor(monitor)
    }
}

fn monitor(monitor: &Monitor) -> Option<Grab> {
    let (position, size) = (monitor.position(), monitor.size());
    let (x, y, width, height) = (position.x, position.y, size.width, size.height);
    let hdr_scale = win32::display_config::rect_hdr_white_scale(x, y, width, height);
    let rgba = super::hdr::pick_monitor(
        hdr_scale,
        win32::notification_state::exclusive_fullscreen_in_front(),
        |scale| win32::graphics_capture::grab_screen_hdr((x, y, width, height), scale, WGC_WAIT),
        || win32::screen_capture::capture(x, y, width, height),
        || win32::graphics_capture::grab_screen(x, y, width, height, WGC_WAIT),
    )?;
    Some(Grab { origin: (position.x, position.y), width: size.width, height: size.height, scale: 1.0, rgba })
}

pub(super) fn window_image(
    handle: u64,
    _scale: f64,
    reference: Option<(u32, u32, &[u8])>,
) -> Option<(u32, u32, Vec<u8>)> {
    let hwnd = windows::Win32::Foundation::HWND(handle as usize as *mut core::ffi::c_void);
    win32::display_config::window_hdr_white_scale(hwnd)
        .and_then(|scale| win32::graphics_capture::grab_window_hdr(hwnd, scale, reference, WGC_WAIT))
        .or_else(|| win32::graphics_capture::grab_window(hwnd, WGC_WAIT))
}

pub(super) fn window_with_native_shadow(_handle: u64, _scale: f64) -> Option<(u32, u32, Vec<u8>)> {
    None
}

pub(super) fn units_per_css(scale: f64) -> f64 {
    scale
}

pub(super) fn prepare_overlay(_app: &AppHandle, window: &WebviewWindow) {
    let Ok(hwnd) = window.hwnd() else { return };
    if let Err(error) = win32::dwm::disable_transitions(hwnd) {
        eprintln!("screenshot overlay keeps its show/hide animation: {error}");
    }
    if !win32::window::exclude_from_capture(hwnd, true) {
        eprintln!("the screenshot overlay could not be left out of screen captures");
    }
}

pub(super) fn close_overlay(_app: &AppHandle, window: WebviewWindow) {
    if let Err(error) = window.destroy() {
        eprintln!("could not close a screenshot window: {error}");
    }
}

pub(super) fn finish_overlays(app: &AppHandle, windows: Vec<WebviewWindow>) {
    if windows.is_empty() {
        return;
    }
    for window in &windows {
        let _ = app.emit_to(window.label(), ENDED_EVENT, ());
        let _ = window.set_ignore_cursor_events(true);
        let _ = window.hide();
        crate::webview_memory::hidden(window);
    }
    let parked = PARKED.fetch_add(1, Ordering::SeqCst) + 1;
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(KEEP_PARKED);
        if PARKED.load(Ordering::SeqCst) == parked {
            super::session::discard_parked(&app);
        }
    });
}

pub(super) fn take_foreground(window: &WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        let _ = win32::window::force_foreground(hwnd);
    }
}

pub(super) fn prepare_pin(window: &WebviewWindow) {
    if let Ok(hwnd) = window.hwnd() {
        let _ = win32::dwm::disable_transitions(hwnd);
    }
}

pub(super) fn has_permission() -> bool {
    true
}

pub(super) fn grab_region_rgba(x: i32, y: i32, width: u32, height: u32, _scale: f64) -> Result<(u32, u32, Vec<u8>), String> {
    win32::screen_capture::capture(x, y, width, height)
        .map(|rgba| (width, height, rgba))
        .ok_or_else(|| "Failed to capture the requested screen region.".to_string())
}

pub(super) fn drag_file(window: &WebviewWindow, path: PathBuf) -> Result<(), String> {
    window.hwnd().map_err(|error| error.to_string()).and_then(|hwnd| win32::ole::drag_files(hwnd, &[path])).map(|_| ())
}
