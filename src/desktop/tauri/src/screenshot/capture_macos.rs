use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    time::Duration,
};

use tauri::{AppHandle, Monitor, WebviewWindow};

use crate::island::screen;
use crate::macos::{
    island_panel,
    page_buffer::PageBuffer,
    screen_capture::{self, Leave},
};

const PRIVACY_PAGE: &str = "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";
const PANEL_WAIT: Duration = Duration::from_secs(2);
pub(super) const PARKS_OVERLAYS: bool = false;

static ASKED: AtomicBool = AtomicBool::new(false);
static OVERLAYS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub(super) type FrameBytes = PageBuffer;

pub(super) struct Grab {
    pub(super) origin: (i32, i32),
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) scale: f64,
    pub(super) rgba: FrameBytes,
}

pub(super) fn prewarm() {
    screen_capture::prewarm();
}

pub(super) fn ensure_access() -> Result<(), String> {
    if screen_capture::has_access() {
        return Ok(());
    }
    if ASKED.swap(true, Ordering::SeqCst) {
        let _ = tauri_plugin_opener::open_url(PRIVACY_PAGE, None::<&str>);
    } else {
        screen_capture::ask_for_access();
    }
    Err("Screenshots need the Screen Recording permission in System Settings → Privacy & Security.".to_string())
}

pub(super) fn planned(monitor: &Monitor) -> Grab {
    let origin = screen::monitor_origin(monitor);
    let size = screen::monitor_size(monitor);
    let pixels = |points: u32| (f64::from(points) * monitor.scale_factor()).round().max(1.0) as u32;
    let width = pixels(size.width);
    let scale = f64::from(width) / f64::from(size.width.max(1));
    Grab { origin: (origin.x, origin.y), width, height: pixels(size.height), scale, rgba: FrameBytes::default() }
}

pub(super) struct Batch(Vec<Mutex<Option<screen_capture::Pending<FrameBytes>>>>);

pub(super) fn start(monitors: &[Monitor]) -> Batch {
    let overlays = OVERLAYS.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let areas = monitors
        .iter()
        .map(|monitor| {
            let origin = screen::monitor_origin(monitor);
            let size = screen::monitor_size(monitor);
            let planned = planned(monitor);
            let pixels = format!("{}x{}", planned.width, planned.height);
            let mark: screen_capture::Mark = Arc::new(move |stage: &str| super::timing::opened(&format!("{stage} {pixels}")));
            screen_capture::Area {
                rect: (f64::from(origin.x), f64::from(origin.y), f64::from(size.width), f64::from(size.height)),
                scale: monitor.scale_factor(),
                leave: Leave::Windows(overlays.clone()),
                mark: Some(mark),
            }
        })
        .collect();
    Batch(screen_capture::capture_all(areas).into_iter().map(|pending| Mutex::new(Some(pending))).collect())
}

impl Batch {
    pub(super) fn monitor(&self, index: usize, monitor: &Monitor) -> Option<Grab> {
        let pending = self.0.get(index)?.lock().unwrap_or_else(PoisonError::into_inner).take()?;
        let shot = pending.wait()?;
        let origin = screen::monitor_origin(monitor);
        let size = screen::monitor_size(monitor);
        let scale = f64::from(shot.width) / f64::from(size.width.max(1));
        Some(Grab { origin: (origin.x, origin.y), width: shot.width, height: shot.height, scale, rgba: shot.rgba })
    }
}

pub(super) struct AreaCapture {
    rect: (f64, f64, f64, f64),
    scale: f64,
}

impl AreaCapture {
    pub(super) fn open((x, y, width, height): (i32, i32, u32, u32), scale: f64) -> Self {
        Self { rect: (f64::from(x), f64::from(y), f64::from(width), f64::from(height)), scale }
    }

    pub(super) fn grab(&mut self) -> Option<(u32, u32, Vec<u8>)> {
        screen_capture::capture(self.rect, self.scale, Leave::OwnWindows).map(|shot| (shot.width, shot.height, shot.rgba))
    }
}

pub(super) fn window_image(
    window_id: u64,
    scale: f64,
    _reference: Option<(u32, u32, &[u8])>,
) -> Option<(u32, u32, Vec<u8>)> {
    let id = u32::try_from(window_id).ok()?;
    screen_capture::capture_window(id, scale, true).map(|shot| (shot.width, shot.height, shot.rgba))
}

pub(super) fn window_with_native_shadow(window_id: u64, scale: f64) -> Option<(u32, u32, Vec<u8>)> {
    let id = u32::try_from(window_id).ok()?;
    screen_capture::capture_window(id, scale, false).map(|shot| (shot.width, shot.height, shot.rgba))
}

pub(super) fn units_per_css(_scale: f64) -> f64 {
    1.0
}

pub(super) fn prepare_overlay(app: &AppHandle, window: &WebviewWindow) {
    let (sender, receiver) = mpsc::channel();
    let target = window.clone();
    let queued = app.run_on_main_thread(move || {
        let _ = sender.send(island_panel::make_overlay_panel(&target));
    });
    let result = queued.map_err(|error| error.to_string()).and_then(|()| receiver.recv_timeout(PANEL_WAIT).map_err(|error| error.to_string()).and_then(|made| made));
    match result {
        Ok(number) => OVERLAYS.lock().unwrap_or_else(PoisonError::into_inner).push(number),
        Err(error) => eprintln!("the screenshot overlay stays a normal window: {error}"),
    }
}

pub(super) fn close_overlay(app: &AppHandle, window: WebviewWindow) {
    OVERLAYS.lock().unwrap_or_else(PoisonError::into_inner).clear();
    let handle = app.clone();
    let queued = app.run_on_main_thread(move || {
        island_panel::forget_panel(&handle, window.label());
        if let Err(error) = window.destroy() {
            eprintln!("could not close a screenshot window: {error}");
        }
    });
    if let Err(error) = queued {
        eprintln!("could not close a screenshot window: {error}");
    }
}

pub(super) fn finish_overlays(app: &AppHandle, windows: Vec<WebviewWindow>) {
    for window in windows {
        close_overlay(app, window);
    }
}

pub(super) fn prepare_pin(_window: &WebviewWindow) {}

pub(super) fn has_permission() -> bool {
    screen_capture::has_access()
}

pub(super) fn grab_region_rgba(x: i32, y: i32, width: u32, height: u32, scale: f64) -> Result<(u32, u32, Vec<u8>), String> {
    if !screen_capture::has_access() {
        return Err("Screen Recording permission is required in System Settings → Privacy & Security.".to_string());
    }
    screen_capture::capture((f64::from(x), f64::from(y), f64::from(width), f64::from(height)), scale.max(1.0), Leave::OwnWindows)
        .map(|shot| (shot.width, shot.height, shot.rgba))
        .ok_or_else(|| "Failed to capture the requested screen region.".to_string())
}

pub(super) fn drag_file(window: &WebviewWindow, path: PathBuf) -> Result<(), String> {
    let image = std::fs::read(&path).map_err(|error| format!("Failed to read {}: {error}", path.display()))?;
    drag::start_drag(window, drag::DragItem::Files(vec![path]), drag::Image::Raw(image), |_, _| {}, drag::Options::default())
        .map_err(|error| format!("Failed to start the drag: {error}"))
}
