use serde::Serialize;
use std::{
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{AppHandle, Emitter, WebviewWindow, WindowEvent};

use super::{
    banner_hit::{banner_rect, ISLAND_BANNER_HOVER_CHANGED_EVENT},
    drag_passthrough::{external_drag_passthrough, ExternalDragGuard},
    hover_haptic::{perform_strength, HoverHapticTracker},
    edge_hover::EdgeHover,
    edge_push::{EdgePush, ISLAND_EDGE_PUSH_EVENT},
    hover_linger::HoverLinger,
    hover_report::HoverReport,
    resize,
    geometry::{
        cursor_near_island, cursor_near_stage, cursor_on_island, gaze_cursor_point, island_rect,
        hover_inside, passthrough_sleep_duration, should_ignore_cursor, slide_target, stage_point, DimWakeTracker, IslandOnScreen,
    },
    state::{mutate_window_state, read_window_state, IslandMode, IslandWindowState},
    ISLAND_DIM_WAKE_EVENT,
};
use super::screen;

const ISLAND_HOVER_CHANGED_EVENT: &str = "island-hover-changed";
const ISLAND_HOLD_CHANGED_EVENT: &str = "island-hold-changed";
const ISLAND_CURSOR_MOVED_EVENT: &str = "island-cursor-moved";
const ISLAND_HIDE_HINTS_EVENT: &str = "island-hide-hints";
const CURSOR_EVENT_EVERY_TICKS: u32 = 3;
const FRAME_SYNC_TTL: Duration = Duration::from_secs(2);
const GEOMETRY_WAKE_MIN_INTERVAL: Duration = Duration::from_millis(16);

static CURSOR_TRACKING: AtomicBool = AtomicBool::new(false);
static HINTS_POSSIBLE: AtomicBool = AtomicBool::new(false);
static FORCE_IGNORE_RESYNC: AtomicBool = AtomicBool::new(true);
static WINDOW_FRAME: Mutex<WindowFrameCache> = Mutex::new(WindowFrameCache::new());
static PASSTHROUGH_THREAD: Mutex<Option<thread::Thread>> = Mutex::new(None);
static GEOMETRY_WAKE_THROTTLE: Mutex<WakeThrottle> = Mutex::new(WakeThrottle::new());

#[derive(Debug, Default, Clone, Copy)]
struct WakeThrottle {
    last_wake: Option<Instant>,
}

impl WakeThrottle {
    const fn new() -> Self {
        Self { last_wake: None }
    }

    fn allow(&mut self, now: Instant, min_interval: Duration) -> bool {
        if self.last_wake.is_some_and(|at| now.saturating_duration_since(at) < min_interval) {
            return false;
        }
        self.last_wake = Some(now);
        true
    }

    fn note_immediate(&mut self, now: Instant) {
        self.last_wake = Some(now);
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct IgnoreCursorSync {
    applied: Option<bool>,
}

impl IgnoreCursorSync {
    fn reset(&mut self) {
        self.applied = None;
    }

    fn needs_apply(self, should_ignore: bool) -> bool {
        self.applied != Some(should_ignore)
    }

    fn record(&mut self, should_ignore: bool) {
        self.applied = Some(should_ignore);
    }
}

fn unpark_passthrough_thread() {
    let handle = PASSTHROUGH_THREAD.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(handle) = handle {
        handle.unpark();
    }
}

pub(crate) fn wake() {
    GEOMETRY_WAKE_THROTTLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .note_immediate(Instant::now());
    unpark_passthrough_thread();
}

fn wake_throttled() {
    let allowed = GEOMETRY_WAKE_THROTTLE
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .allow(Instant::now(), GEOMETRY_WAKE_MIN_INTERVAL);
    if allowed {
        unpark_passthrough_thread();
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WindowFrame {
    pub(crate) left: f64,
    pub(crate) top: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) visible: bool,
}

#[derive(Debug, Clone, Copy)]
struct WindowFrameCache {
    frame: Option<WindowFrame>,
    synced_at: Option<Instant>,
    dirty: bool,
}

impl WindowFrameCache {
    const fn new() -> Self {
        Self { frame: None, synced_at: None, dirty: true }
    }

    fn needs_sync(&self, now: Instant) -> bool {
        self.frame.is_none()
            || self.dirty
            || self.synced_at.is_none_or(|at| now.saturating_duration_since(at) >= FRAME_SYNC_TTL)
    }

    fn update(&mut self, frame: WindowFrame, now: Instant) {
        self.frame = Some(frame);
        self.synced_at = Some(now);
        self.dirty = false;
    }

    fn mark_dirty(&mut self) {
        self.dirty = true;
    }

    fn note_position(&mut self, left: f64, top: f64) {
        if let Some(frame) = self.frame.as_mut() {
            frame.left = left;
            frame.top = top;
        } else {
            self.dirty = true;
        }
    }

    fn note_size(&mut self, width: f64, height: f64) {
        if let Some(frame) = self.frame.as_mut() {
            frame.width = width.max(1.0);
            frame.height = height.max(1.0);
        } else {
            self.dirty = true;
        }
    }

    fn note_visible(&mut self, visible: bool) {
        if let Some(frame) = self.frame.as_mut() {
            frame.visible = visible;
        } else {
            self.dirty = true;
        }
    }
}

pub(super) fn forget_main_window() {
    *WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner) = WindowFrameCache::new();
    FORCE_IGNORE_RESYNC.store(true, Ordering::SeqCst);
}

pub(crate) fn note_main_window_dirty() {
    WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).mark_dirty();
    wake_throttled();
}

pub(crate) fn note_main_window_position(x: i32, y: i32) {
    WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).note_position(f64::from(x), f64::from(y));
    wake_throttled();
}

pub(crate) fn note_main_window_size(width: u32, height: u32) {
    WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).note_size(f64::from(width), f64::from(height));
    wake_throttled();
}

pub(crate) fn note_main_window_visible(visible: bool) {
    WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).note_visible(visible);
    if visible {
        FORCE_IGNORE_RESYNC.store(true, Ordering::SeqCst);
        wake();
    }
}

pub(crate) fn cached_main_window_frame() -> Option<WindowFrame> {
    WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).frame
}

fn sample_window_frame(target: &WebviewWindow) -> Option<WindowFrame> {
    let visible = target.is_visible().unwrap_or(true);
    let scale = target.scale_factor().ok()?;
    let pos = target.outer_position().ok()?.to_logical::<f64>(scale);
    let size = target.outer_size().ok()?.to_logical::<f64>(scale);
    Some(WindowFrame {
        left: pos.x.round(),
        top: pos.y.round(),
        width: size.width.round().max(1.0),
        height: size.height.round().max(1.0),
        visible,
    })
}

fn read_window_frame_on_main(window: &WebviewWindow) -> Option<WindowFrame> {
    let target = window.clone();
    let (tx, rx) = mpsc::sync_channel(1);
    if window
        .run_on_main_thread(move || {
            let _ = tx.send(sample_window_frame(&target));
        })
        .is_err()
    {
        return None;
    }
    rx.recv().ok().flatten()
}

fn current_window_frame(window: &WebviewWindow, now: Instant) -> Option<WindowFrame> {
    {
        let cache = WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner);
        if !cache.needs_sync(now) {
            return cache.frame;
        }
    }
    let fresh = read_window_frame_on_main(window);
    if let Some(frame) = fresh {
        WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).update(frame, now);
        Some(frame)
    } else {
        WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).frame
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
struct CursorPoint {
    x: f64,
    y: f64,
}

#[derive(Debug, Clone, Copy)]
struct Pointer {
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    cursor_x: f64,
    cursor_y: f64,
}

#[tauri::command]
pub fn set_island_cursor_tracking(enabled: bool) {
    CURSOR_TRACKING.store(enabled, Ordering::Relaxed);
    if enabled {
        wake();
    }
}

pub(crate) fn sync_after_overlay_close_on_main(app: &AppHandle) {
    FORCE_IGNORE_RESYNC.store(true, Ordering::SeqCst);
    if let Ok(window) = super::main_window(app) {
        if let Some(frame) = sample_window_frame(&window) {
            WINDOW_FRAME
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .update(frame, Instant::now());
            if frame.visible {
                let state = read_window_state();
                let pointer = pointer_from_frame(frame);
                let raw_inside = pointer.is_some_and(|pointer| {
                    cursor_on_island(
                        pointer.left,
                        pointer.top,
                        pointer.width,
                        pointer.height,
                        pointer.cursor_x,
                        pointer.cursor_y,
                        state,
                    )
                });
                let is_on_banner = pointer.is_some_and(|pointer| on_banner(state, pointer));
                let should_ignore = should_ignore_cursor(state, raw_inside, is_on_banner);
                let _ = window.set_ignore_cursor_events(should_ignore);
            }
        } else {
            WINDOW_FRAME.lock().unwrap_or_else(PoisonError::into_inner).mark_dirty();
        }
    }
    wake();
}

pub(crate) fn hide_transient_hints(app: &AppHandle) -> bool {
    let Ok(window) = super::main_window(app) else {
        return false;
    };
    let _ = window.emit(ISLAND_HIDE_HINTS_EVENT, ());
    HINTS_POSSIBLE.load(Ordering::SeqCst)
}

fn pointer_from_frame(frame: WindowFrame) -> Option<Pointer> {
    let (cursor_x, cursor_y) = screen::cursor_position()?;
    Some(Pointer {
        left: frame.left,
        top: frame.top,
        width: frame.width.max(1.0),
        height: frame.height.max(1.0),
        cursor_x,
        cursor_y,
    })
}

pub(crate) fn island_on_screen(window: &WebviewWindow) -> Option<IslandOnScreen> {
    let position = screen::window_position(window).ok()?;
    let size = screen::window_size(window).ok()?;
    Some(island_rect(
        f64::from(position.x),
        f64::from(position.y),
        f64::from(size.width.max(1)),
        f64::from(size.height.max(1)),
        read_window_state(),
    ))
}

fn stage_cursor(pointer: Pointer) -> CursorPoint {
    let (x, y) = stage_point(pointer.left, pointer.top, pointer.width, pointer.cursor_x, pointer.cursor_y);
    CursorPoint { x, y }
}

fn on_banner(state: IslandWindowState, pointer: Pointer) -> bool {
    let Some(rect) = banner_rect() else {
        return false;
    };
    if !matches!(state.mode, IslandMode::Collapsed) || state.is_tucked {
        return false;
    }
    let point = stage_cursor(pointer);
    rect.contains(point.x, point.y)
}

fn emit_hover(window: &WebviewWindow, (inside, on_banner): (Option<bool>, Option<bool>)) {
    if let Some(inside) = inside {
        let _ = window.emit(ISLAND_HOVER_CHANGED_EVENT, inside);
    }
    if let Some(on_banner) = on_banner {
        let _ = window.emit(ISLAND_BANNER_HOVER_CHANGED_EVENT, on_banner);
    }
}

pub(super) fn start_cursor_passthrough_loop(window: WebviewWindow, generation: u64) {
    window.on_window_event(|event| match event {
        WindowEvent::Moved(_) | WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
            note_main_window_dirty();
        }
        _ => {}
    });
    let _ = thread::Builder::new().name("island-passthrough".into()).spawn(move || {
        *PASSTHROUGH_THREAD.lock().unwrap_or_else(PoisonError::into_inner) = Some(thread::current());
        let mut ignoring_cursor = IgnoreCursorSync::default();
        let mut hover = HoverReport::default();
        let mut was_held = false;
        let mut tick: u32 = 0;
        let mut last_cursor: Option<CursorPoint> = None;
        let mut dim_wake = DimWakeTracker::default();
        let mut external_drag_guard = ExternalDragGuard::default();
        let mut linger = HoverLinger::default();
        let mut edge_hover = EdgeHover::default();
        let mut edge_push = EdgePush::default();
        let mut hover_haptic = HoverHapticTracker::default();

        while super::lifecycle::alive(generation) {
            if FORCE_IGNORE_RESYNC.swap(false, Ordering::SeqCst) {
                ignoring_cursor.reset();
            }
            let now = Instant::now();
            let frame = current_window_frame(&window, now);
            if frame.is_some_and(|frame| !frame.visible) {
                ignoring_cursor.reset();
                dim_wake = DimWakeTracker::default();
                external_drag_guard = ExternalDragGuard::default();
                linger = HoverLinger::default();
                edge_hover = EdgeHover::default();
                edge_push = EdgePush::default();
                hover_haptic.reset();
                emit_hover(&window, hover.hidden());
                thread::park_timeout(passthrough_sleep_duration(false, false));
                continue;
            }
            let mut state = read_window_state();
            let pointer = frame.and_then(pointer_from_frame);
            let raw_inside = pointer.is_some_and(|pointer| {
                cursor_on_island(pointer.left, pointer.top, pointer.width, pointer.height, pointer.cursor_x, pointer.cursor_y, state)
            });
            let is_near_island = raw_inside
                || pointer.is_some_and(|pointer| {
                    cursor_near_island(pointer.left, pointer.top, pointer.width, pointer.height, pointer.cursor_x, pointer.cursor_y, state)
                });
            let raw_cursor = pointer.map(|pointer| (pointer.cursor_x, pointer.cursor_y));
            if dim_wake.poll(state.dimmed_passthrough(), is_near_island, raw_cursor) {
                state = mutate_window_state(|current| {
                    current.is_dimmed = false;
                    *current
                });
                let _ = window.emit(ISLAND_DIM_WAKE_EVENT, ());
            }
            let panel = pointer.map(|p| island_rect(p.left, p.top, p.width, p.height, state));
            let is_on_banner = pointer.is_some_and(|p| on_banner(state, p));
            let button_down = crate::macos::input::is_left_button_down();
            let external_drag = external_drag_guard.poll(
                button_down,
                raw_inside,
                is_on_banner,
                state.is_dragging || resize::is_resizing(),
            );
            let drag_passthrough = external_drag_passthrough(state, external_drag);
            let stage = pointer.map(|p| (p.left, p.top, p.width, p.height));
            let is_inside = if drag_passthrough {
                edge_hover.forget();
                edge_push.forget();
                false
            } else {
                let hovered = linger.poll(state, hover_inside(state, raw_inside), panel, raw_cursor);
                if edge_push.poll(state, stage, raw_cursor, button_down, now) {
                    let _ = window.emit(ISLAND_EDGE_PUSH_EVENT, ());
                }
                edge_hover.poll(state, hovered, stage, raw_cursor) || resize::is_resizing()
            };
            let slide = slide_target();
            let sliding = slide.is_some();
            let landing = slide.zip(pointer).map(|((x, y), p)| (f64::from(x), f64::from(y), p.width, p.height));
            let takes_press = raw_inside || edge_hover.catches_press(landing, state, raw_cursor);
            let should_ignore = drag_passthrough || should_ignore_cursor(state, takes_press, is_on_banner);

            if ignoring_cursor.needs_apply(should_ignore) && window.set_ignore_cursor_events(should_ignore).is_ok() {
                ignoring_cursor.record(should_ignore);
            }
            if !sliding {
                if let Some(strength) = hover_haptic.poll(state, is_inside, now) {
                    let _ = window.run_on_main_thread(move || perform_strength(strength));
                }
            }
            emit_hover(&window, (hover.inside(is_inside, sliding && !edge_hover.parked(), is_near_island), hover.on_banner(is_on_banner, sliding)));

            let held = resize::is_resizing();
            if held != was_held {
                was_held = held;
                let _ = window.emit(ISLAND_HOLD_CHANGED_EVENT, held);
            }

            HINTS_POSSIBLE.store(is_inside, Ordering::SeqCst);

            let near = pointer.is_none_or(|p| cursor_near_stage(p.left, p.top, p.width, p.height, p.cursor_x, p.cursor_y));
            tick = tick.wrapping_add(1);
            let tracking = CURSOR_TRACKING.load(Ordering::Relaxed);
            if !tracking || is_inside || state.is_tucked {
                last_cursor = None;
            } else if tick.is_multiple_of(CURSOR_EVENT_EVERY_TICKS) {
                let point = pointer.map(|p| {
                    let raw = stage_cursor(p);
                    let (x, y) = gaze_cursor_point((raw.x, raw.y), near);
                    CursorPoint { x, y }
                });
                if point.is_some() && point != last_cursor {
                    last_cursor = point;
                    let _ = window.emit(ISLAND_CURSOR_MOVED_EVENT, point);
                }
            }

            let active = is_inside || is_on_banner || held || near;
            thread::park_timeout(passthrough_sleep_duration(true, active));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frame_cache_stays_clean_within_ttl_and_invalidates_on_dirty_or_expiry() {
        let start = Instant::now();
        let mut cache = WindowFrameCache::new();
        assert!(cache.needs_sync(start));
        let frame = WindowFrame { left: 100.0, top: 0.0, width: 820.0, height: 460.0, visible: true };
        cache.update(frame, start);
        assert!(!cache.needs_sync(start + Duration::from_millis(500)));
        cache.note_position(140.0, 12.0);
        cache.note_size(900.0, 500.0);
        cache.note_visible(false);
        assert!(!cache.needs_sync(start + Duration::from_millis(500)));
        assert_eq!(cache.frame, Some(WindowFrame { left: 140.0, top: 12.0, width: 900.0, height: 500.0, visible: false }));
        cache.mark_dirty();
        assert!(cache.needs_sync(start + Duration::from_millis(500)));
        cache.update(frame, start + Duration::from_millis(500));
        assert!(!cache.needs_sync(start + Duration::from_millis(2400)));
        assert!(cache.needs_sync(start + Duration::from_millis(2500)));
    }

    #[test]
    fn ignore_cursor_sync_always_applies_initial_state_and_reapplies_after_reset() {
        let mut sync = IgnoreCursorSync::default();
        assert!(sync.needs_apply(false));
        assert!(sync.needs_apply(true));
        sync.record(false);
        assert!(!sync.needs_apply(false));
        assert!(sync.needs_apply(true));
        sync.reset();
        assert!(sync.needs_apply(false));
        sync.record(true);
        assert!(!sync.needs_apply(true));
        sync.reset();
        assert!(sync.needs_apply(true));
    }

    #[test]
    fn geometry_wake_throttle_coalesces_bursts_and_respects_immediate_wakes() {
        let start = Instant::now();
        let interval = GEOMETRY_WAKE_MIN_INTERVAL;
        let mut throttle = WakeThrottle::new();
        assert!(throttle.allow(start, interval));
        assert!(!throttle.allow(start + Duration::from_millis(4), interval));
        assert!(!throttle.allow(start + Duration::from_millis(15), interval));
        assert!(throttle.allow(start + interval, interval));
        assert!(!throttle.allow(start + interval + Duration::from_millis(8), interval));
        let immediate_at = start + interval + Duration::from_millis(10);
        throttle.note_immediate(immediate_at);
        assert!(!throttle.allow(immediate_at + Duration::from_millis(10), interval));
        assert!(throttle.allow(immediate_at + interval, interval));
    }
}

