mod bounds;
#[cfg(target_os = "macos")]
mod dock_icon;
mod focus;
mod plugin_requests;
#[cfg(target_os = "macos")]
mod mac_chrome;
pub(crate) mod open_trace;
mod sizing;
#[cfg(test)]
mod tests;

use bounds::{LayoutSizes, SavedBounds};
use focus::Focus;
use open_trace::WindowTrace;
pub use sizing::{SettingsLayout, Size};
use std::{
    sync::{Mutex, OnceLock, PoisonError},
    thread,
    time::{Duration, Instant},
};
use tauri::{
    AppHandle, Emitter, Manager, Monitor, PhysicalPosition, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};

pub const WINDOW_LABEL: &str = "settings";
const PLUGINS_SECTION: &str = "pluginsV3";
const REOPENED_EVENT: &str = "settings-window-reopened";

const SHOW_FALLBACK_DELAY: Duration = Duration::from_millis(600);
const LAYOUT_RESIZE_DURATION: Duration = Duration::from_millis(240);
const SAVE_DEBOUNCE_DELAY: Duration = Duration::from_millis(400);
const INIT_SUPPRESS_DELAY: Duration = Duration::from_millis(300);
const ANIMATION_SUPPRESS_TAIL: Duration = Duration::from_millis(200);

#[derive(Clone, Copy, Debug)]
struct NormalRect {
    x: i32,
    y: i32,
    width: f64,
    height: f64,
}

#[derive(Default)]
struct Tracker {
    layout: SettingsLayout,
    normal: Option<NormalRect>,
    maximized: bool,
    sizes: LayoutSizes,
    pending_maximize: bool,
    last_applied_size: Option<Size>,
    suppress_events_until: Option<Instant>,
    save_generation: u64,
}

impl Tracker {
    fn snapshot(&self) -> Option<SavedBounds> {
        let rect = self.normal?;
        Some(SavedBounds {
            version: bounds::BOUNDS_VERSION,
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
            maximized: self.maximized,
            layout: Some(self.layout.clone()),
            sizes: self.sizes.clone(),
        })
    }

    fn is_suppressed(&self) -> bool {
        self.suppress_events_until
            .is_some_and(|until| Instant::now() < until)
    }

    fn suppress_for(&mut self, duration: Duration) {
        let deadline = Instant::now() + duration;
        self.suppress_events_until = Some(match self.suppress_events_until {
            Some(existing) if existing > deadline => existing,
            _ => deadline,
        });
    }
}

static PENDING_TRACE: Mutex<Option<WindowTrace>> = Mutex::new(None);
static TRACKER: OnceLock<Mutex<Tracker>> = OnceLock::new();

pub fn open(app: &AppHandle) -> Result<(), String> {
    open_at(app, None)
}

fn open_plugin(app: &AppHandle, plugin: &str) -> Result<(), String> {
    open_at(app, Some(Focus { section: PLUGINS_SECTION, plugin: Some(plugin) }))
}

pub(crate) fn open_section(app: &AppHandle, section: &str) -> Result<(), String> {
    open_at(app, Some(Focus { section, plugin: None }))
}

fn open_at(app: &AppHandle, focus: Option<Focus>) -> Result<(), String> {
    if let Some(window) = app.get_webview_window(WINDOW_LABEL) {
        let mut trace = WindowTrace::begin(WINDOW_LABEL, "reuse");
        crate::webview_memory::showing(&window);
        let _ = window.unminimize();
        let _ = window.emit_to(WINDOW_LABEL, REOPENED_EVENT, ());
        if let Some(focus) = focus {
            if let Err(error) = window.eval(focus::in_open_window(focus)) {
                eprintln!("failed to ask settings for the {} page: {error}", focus.section);
            }
        }
        let shown = reveal(&window);
        trace.mark("show");
        trace.finish(app, None);
        return shown;
    }
    let mut trace = WindowTrace::begin(WINDOW_LABEL, "create");

    let mut config = app
        .config()
        .app
        .windows
        .iter()
        .find(|window| window.label == WINDOW_LABEL)
        .ok_or_else(|| "Settings window config was not found.".to_string())?
        .clone();
    #[cfg(target_os = "macos")]
    mac_chrome::apply(&mut config);
    let min = Size {
        width: config.min_width.unwrap_or(sizing::DEFAULT_MIN_WIDTH),
        height: config.min_height.unwrap_or(sizing::DEFAULT_MIN_HEIGHT),
    };
    let monitors = app.available_monitors().unwrap_or_default();
    let saved = bounds::load(app);
    let layout = saved
        .as_ref()
        .and_then(|saved| saved.layout.clone())
        .unwrap_or_default();
    let saved_screen = saved
        .as_ref()
        .and_then(|saved| bounds::screen_of(saved, &monitors));
    let screen = saved_screen.cloned().or_else(|| island_screen(app));
    let screen_size = screen.as_ref().map(logical_work_area);

    let saved_layout_size = saved.as_ref().and_then(|saved| saved.size_for(&layout));
    let size = resolve_size(saved_layout_size, &layout, None, min, screen_size);
    config.width = size.width;
    config.height = size.height;

    let initial_position = match (saved.as_ref(), saved_screen, screen.as_ref()) {
        (Some(saved), Some(target_screen), _) => {
            let scale = target_screen.scale_factor();
            let phys_w = (size.width * scale).round().max(1.0) as i32;
            let phys_h = (size.height * scale).round().max(1.0) as i32;
            let (x, y) = bounds::clamp_position(
                saved.x,
                saved.y,
                phys_w,
                phys_h,
                bounds::work_area_tuple(target_screen),
            );
            Some((x, y, phys_w, phys_h))
        }
        (_, _, Some(target_screen)) => {
            let pos = centered(target_screen, size);
            let scale = target_screen.scale_factor();
            let phys_w = (size.width * scale).round().max(1.0) as i32;
            let phys_h = (size.height * scale).round().max(1.0) as i32;
            Some((pos.x, pos.y, phys_w, phys_h))
        }
        _ => None,
    };

    {
        let mut tracker = lock_tracker();
        tracker.layout = layout;
        tracker.sizes = saved
            .as_ref()
            .map(|saved| saved.sizes.clone())
            .unwrap_or_default();
        tracker.maximized = saved.as_ref().is_some_and(|saved| saved.maximized);
        tracker.pending_maximize = tracker.maximized;
        tracker.last_applied_size = Some(size);
        tracker.normal = initial_position.map(|(x, y, _, _)| NormalRect {
            x,
            y,
            width: size.width,
            height: size.height,
        });
        tracker.suppress_for(INIT_SUPPRESS_DELAY);
    }

    let mut builder = WebviewWindowBuilder::from_config(app, &config)
        .map_err(|error| error.to_string())?
        .visible(false);
    if let Some(focus) = focus {
        builder = builder.initialization_script(focus::before_first_load(focus));
    }
    let window = builder
        .build()
        .map_err(|error| error.to_string())?;
    if let Some((x, y, phys_w, phys_h)) = initial_position {
        let _ = crate::platform::window_frame::place_physical(&window, x, y, phys_w, phys_h);
    }

    let tracked = window.clone();
    window.on_window_event(move |event| match event {
        WindowEvent::Moved(_) => record_geometry(&tracked, false),
        WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            record_geometry(&tracked, true);
        }
        WindowEvent::CloseRequested { .. } => flush_window_bounds(&tracked),
        WindowEvent::Destroyed => {
            crate::webview_memory::forget(WINDOW_LABEL);
            #[cfg(target_os = "macos")]
            dock_icon::hide(tracked.app_handle());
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

fn resolve_size(
    saved_layout_size: Option<Size>,
    layout: &SettingsLayout,
    default_size: Option<Size>,
    min: Size,
    screen_size: Option<Size>,
) -> Size {
    match (saved_layout_size, screen_size) {
        (Some(saved_size), Some(screen_size)) => sizing::clamp_saved(saved_size, min, screen_size),
        (Some(saved_size), None) => Size {
            width: saved_size.width.max(min.width),
            height: saved_size.height.max(min.height),
        },
        (None, Some(screen_size)) => {
            sizing::fit(sizing::wanted_for(layout, default_size), min, screen_size)
        }
        (None, None) => {
            let wanted = sizing::wanted_for(layout, default_size);
            Size {
                width: wanted.width.max(min.width),
                height: wanted.height.max(min.height),
            }
        }
    }
}

fn lock_pending() -> std::sync::MutexGuard<'static, Option<WindowTrace>> {
    PENDING_TRACE.lock().unwrap_or_else(PoisonError::into_inner)
}

fn lock_tracker() -> std::sync::MutexGuard<'static, Tracker> {
    TRACKER
        .get_or_init(|| Mutex::new(Tracker::default()))
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
}

fn record_geometry(window: &WebviewWindow, resized: bool) {
    if !window.is_visible().unwrap_or(false) {
        return;
    }
    if window.is_minimized().unwrap_or(true) || window.is_fullscreen().unwrap_or(false) {
        return;
    }
    let is_maximized = window.is_maximized().unwrap_or(false);
    let normal_sample = if is_maximized {
        None
    } else {
        sample_normal_rect(window)
    };
    let generation = {
        let mut tracker = lock_tracker();
        if tracker.is_suppressed() {
            return;
        }
        tracker.maximized = is_maximized;
        if let Some(rect) = normal_sample {
            let sampled_size = Size {
                width: rect.width,
                height: rect.height,
            };
            let size_changed = resized
                && tracker
                    .last_applied_size
                    .is_none_or(|applied| !applied.approx_eq(sampled_size));
            tracker.normal = Some(rect);
            if size_changed {
                let layout = tracker.layout.clone();
                tracker.sizes.set(&layout, sampled_size);
                tracker.last_applied_size = Some(sampled_size);
            }
        }
        tracker.save_generation = tracker.save_generation.wrapping_add(1);
        tracker.save_generation
    };
    schedule_debounced_save(window.app_handle().clone(), generation);
}

fn sample_normal_rect(window: &WebviewWindow) -> Option<NormalRect> {
    let (Ok(position), Ok(size), Ok(scale)) = (
        window.outer_position(),
        window.inner_size(),
        window.scale_factor(),
    ) else {
        return None;
    };
    if size.width == 0 || size.height == 0 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let logical = size.to_logical::<f64>(scale);
    let candidate = Size {
        width: logical.width,
        height: logical.height,
    };
    if !candidate.is_valid() {
        return None;
    }
    Some(NormalRect {
        x: position.x,
        y: position.y,
        width: logical.width,
        height: logical.height,
    })
}

fn schedule_debounced_save(app: AppHandle, generation: u64) {
    thread::spawn(move || {
        thread::sleep(SAVE_DEBOUNCE_DELAY);
        let snapshot = {
            let tracker = lock_tracker();
            if tracker.save_generation != generation {
                return;
            }
            tracker.snapshot()
        };
        if let Some(saved) = snapshot {
            bounds::write(&app, &saved);
        }
    });
}

fn flush_window_bounds(window: &WebviewWindow) {
    let is_minimized = window.is_minimized().unwrap_or(false);
    let is_fullscreen = window.is_fullscreen().unwrap_or(false);
    let is_maximized = !is_minimized && !is_fullscreen && window.is_maximized().unwrap_or(false);
    let normal_sample = if is_minimized || is_maximized || is_fullscreen {
        None
    } else {
        sample_normal_rect(window)
    };
    let snapshot = {
        let mut tracker = lock_tracker();
        if !is_minimized && !is_fullscreen {
            tracker.maximized = is_maximized;
        }
        if let Some(rect) = normal_sample {
            let sampled_size = Size {
                width: rect.width,
                height: rect.height,
            };
            if tracker
                .last_applied_size
                .is_none_or(|applied| !applied.approx_eq(sampled_size))
            {
                let layout = tracker.layout.clone();
                tracker.sizes.set(&layout, sampled_size);
                tracker.last_applied_size = Some(sampled_size);
            }
            tracker.normal = Some(rect);
        }
        tracker.save_generation = tracker.save_generation.wrapping_add(1);
        tracker.snapshot()
    };
    if let Some(saved) = snapshot {
        bounds::write(window.app_handle(), &saved);
    }
}

fn reveal_traced(app: &AppHandle, window: &WebviewWindow, via: &str) -> Result<(), String> {
    let mut trace = lock_pending().take();
    if let Some(trace) = trace.as_mut() {
        trace.mark("ready");
    }
    let shown = reveal(window);
    let should_maximize = {
        let mut tracker = lock_tracker();
        let pending = tracker.pending_maximize;
        tracker.pending_maximize = false;
        if pending {
            tracker.suppress_for(INIT_SUPPRESS_DELAY);
        }
        pending
    };
    if shown.is_ok() && should_maximize {
        let _ = window.maximize();
    }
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
        flush_window_bounds(&window);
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
    default_size: Option<Size>,
) -> Result<(), String> {
    let default_size = default_size.filter(|size| size.is_valid());
    let Some(window) = app.get_webview_window(WINDOW_LABEL) else {
        let mut tracker = lock_tracker();
        tracker.layout = layout;
        return Ok(());
    };
    let duration = if animate {
        LAYOUT_RESIZE_DURATION
    } else {
        Duration::ZERO
    };
    let is_locked_state = window.is_minimized().unwrap_or(false)
        || window.is_maximized().unwrap_or(false)
        || window.is_fullscreen().unwrap_or(false);
    let current_sample = if is_locked_state {
        None
    } else {
        sample_normal_rect(&window)
    };
    let (saved_target, snapshot) = {
        let mut tracker = lock_tracker();
        let prev = tracker.layout.clone();
        let same_layout = prev == layout;
        if same_layout {
            let needs_default_resize = tracker.sizes.get(&layout).is_none()
                && default_size.is_some_and(|wanted| {
                    tracker
                        .last_applied_size
                        .is_none_or(|applied| !applied.approx_eq(wanted))
                });
            if !needs_default_resize {
                return Ok(());
            }
        } else if let Some(rect) = current_sample {
            let sampled_size = Size {
                width: rect.width,
                height: rect.height,
            };
            if tracker
                .last_applied_size
                .is_none_or(|applied| !applied.approx_eq(sampled_size))
            {
                tracker.sizes.set(&prev, sampled_size);
            }
            tracker.normal = Some(rect);
        }
        tracker.layout = layout.clone();
        let saved_target = tracker.sizes.get(&layout);
        if !is_locked_state {
            let next_size = saved_target.unwrap_or_else(|| sizing::wanted_for(&layout, default_size));
            tracker.last_applied_size = Some(next_size);
            tracker.suppress_for(duration + ANIMATION_SUPPRESS_TAIL);
        }
        tracker.save_generation = tracker.save_generation.wrapping_add(1);
        (saved_target, tracker.snapshot())
    };
    if let Some(saved) = snapshot {
        bounds::write(&app, &saved);
    }
    if is_locked_state {
        return Ok(());
    }
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|entry| entry.label == WINDOW_LABEL);
    let min_width = config
        .and_then(|entry| entry.min_width)
        .unwrap_or(sizing::DEFAULT_MIN_WIDTH);
    let min_height = config
        .and_then(|entry| entry.min_height)
        .unwrap_or(sizing::DEFAULT_MIN_HEIGHT);
    let (wanted, screen_margin) = match saved_target {
        Some(saved_size) => (saved_size, 0.0),
        None => (
            sizing::wanted_for(&layout, default_size),
            sizing::SCREEN_MARGIN,
        ),
    };
    let monitor = window
        .current_monitor()
        .ok()
        .flatten()
        .or_else(|| window.primary_monitor().ok().flatten());
    if let Some(monitor) = monitor {
        let fitted = resolve_size(
            saved_target,
            &layout,
            default_size,
            Size {
                width: min_width,
                height: min_height,
            },
            Some(logical_work_area(&monitor)),
        );
        let mut tracker = lock_tracker();
        tracker.last_applied_size = Some(fitted);
        if let Some(normal) = tracker.normal.as_mut() {
            normal.width = fitted.width;
            normal.height = fitted.height;
        }
        if let Some(saved) = tracker.snapshot() {
            bounds::write(&app, &saved);
        }
    }
    crate::platform::window_frame::resize_to_logical(
        &window,
        wanted.width,
        wanted.height,
        min_width,
        min_height,
        screen_margin,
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
