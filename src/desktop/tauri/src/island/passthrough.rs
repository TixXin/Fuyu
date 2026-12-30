use serde::Serialize;
use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};
use tauri::{Emitter, WebviewWindow};
use windows::Win32::Foundation::HWND;

use super::{
    banner_hit::{banner_rect, ISLAND_BANNER_HOVER_CHANGED_EVENT},
    drag_passthrough::{external_drag_passthrough, ExternalDragGuard},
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
use crate::win32;

pub(crate) const ISLAND_HOVER_CHANGED_EVENT: &str = "island-hover-changed";

pub(crate) const ISLAND_HOLD_CHANGED_EVENT: &str = "island-hold-changed";

pub(crate) const ISLAND_CURSOR_MOVED_EVENT: &str = "island-cursor-moved";
const CURSOR_EVENT_EVERY_TICKS: u32 = 3;

static CURSOR_TRACKING: AtomicBool = AtomicBool::new(false);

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
}

const RESTING_TICK: Duration = Duration::from_millis(120);

pub(super) fn start_cursor_passthrough_loop(window: WebviewWindow, generation: u64) {
    let _ = thread::Builder::new().name("island-passthrough".into()).spawn(move || {
        let mut ignoring_cursor = false;
        let mut hover = HoverReport::default();
        let mut was_held = false;
        let hwnd = window.hwnd().ok();
        let mut tick: u32 = 0;
        let mut last_cursor: Option<CursorPoint> = None;
        let mut dim_wake = DimWakeTracker::default();
        let mut external_drag_guard = ExternalDragGuard::default();
        let mut linger = HoverLinger::default();
        let mut edge_hover = EdgeHover::default();
        let mut edge_push = EdgePush::default();
        let mut rest = crate::cursor_rest::CursorRest::default();

        while super::lifecycle::alive(generation) {
            let visible = hwnd.map_or_else(|| window.is_visible().unwrap_or(true), win32::window::is_visible);
            if !visible {
                dim_wake = DimWakeTracker::default();
                external_drag_guard = ExternalDragGuard::default();
                linger = HoverLinger::default();
                edge_hover = EdgeHover::default();
                edge_push = EdgePush::default();
                emit_hover(&window, hover.hidden());
                thread::sleep(passthrough_sleep_duration(false, false));
                continue;
            }
            let pointer = read_pointer(hwnd);
            let (mut state, raw_inside, is_near_island, raw_cursor, panel) = resolve_pointer_state(pointer);
            if dim_wake.poll(state.dimmed_passthrough(), is_near_island, raw_cursor) {
                state = mutate_window_state(|current| {
                    current.is_dimmed = false;
                    *current
                });
                let _ = window.emit(ISLAND_DIM_WAKE_EVENT, ());
            }
            let is_on_banner = pointer.is_some_and(|p| on_banner(state, p));
            let button_down = win32::input::is_any_button_down();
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
                if edge_push.poll(state, stage, raw_cursor, button_down, Instant::now()) {
                    let _ = window.emit(ISLAND_EDGE_PUSH_EVENT, ());
                }
                edge_hover.poll(state, hovered, stage, raw_cursor) || resize::is_resizing()
            };
            let slide = slide_target();
            let sliding = slide.is_some();
            let landing = slide.zip(pointer).map(|((x, y), p)| (f64::from(x), f64::from(y), p.width, p.height));
            let takes_press = raw_inside || edge_hover.catches_press(landing, state, raw_cursor);
            let should_ignore = drag_passthrough || should_ignore_cursor(state, takes_press, is_on_banner);

            if should_ignore != ignoring_cursor
                && window.set_ignore_cursor_events(should_ignore).is_ok()
            {
                ignoring_cursor = should_ignore;
            }

            emit_hover(&window, (hover.inside(is_inside, sliding && !edge_hover.parked(), is_near_island), hover.on_banner(is_on_banner, sliding)));

            let held = resize::is_resizing();
            if held != was_held {
                was_held = held;
                let _ = window.emit(ISLAND_HOLD_CHANGED_EVENT, held);
            }

            let near = pointer.is_none_or(|p| cursor_near_stage(p.left, p.top, p.width, p.height, p.cursor_x, p.cursor_y));
            tick = tick.wrapping_add(1);
            let tracking = CURSOR_TRACKING.load(Ordering::Relaxed);
            if !tracking || is_inside || state.is_tucked {
                last_cursor = None;
            } else if tick.is_multiple_of(CURSOR_EVENT_EVERY_TICKS) {
                let point = pointer.map(|p| gaze_cursor_for(p, near));
                if point.is_some() && point != last_cursor {
                    last_cursor = point;
                    let _ = window.emit(ISLAND_CURSOR_MOVED_EVENT, point);
                }
            }

            let active = is_inside || is_on_banner || held || near;
            let resting = rest.observe(pointer.map(|p| (p.cursor_x, p.cursor_y)));
            thread::sleep(if resting && !active { RESTING_TICK } else { passthrough_sleep_duration(true, active) });
        }
    });
}

fn emit_hover(window: &WebviewWindow, (inside, on_banner): (Option<bool>, Option<bool>)) {
    if let Some(inside) = inside {
        let _ = window.emit(ISLAND_HOVER_CHANGED_EVENT, inside);
    }
    if let Some(on_banner) = on_banner {
        let _ = window.emit(ISLAND_BANNER_HOVER_CHANGED_EVENT, on_banner);
    }
}

fn stage_cursor(pointer: Pointer) -> CursorPoint {
    let (x, y) = stage_point(pointer.left, pointer.top, pointer.width, pointer.cursor_x, pointer.cursor_y);
    CursorPoint { x, y }
}

fn gaze_cursor_for(pointer: Pointer, near_stage: bool) -> CursorPoint {
    let point = stage_cursor(pointer);
    let (x, y) = gaze_cursor_point((point.x, point.y), near_stage);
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

pub(crate) fn island_on_screen(window: &WebviewWindow) -> Option<IslandOnScreen> {
    let window_rect = win32::window::window_rect(window.hwnd().ok()?)?;
    let window_width = (window_rect.right - window_rect.left).max(1) as f64;
    let window_height = (window_rect.bottom - window_rect.top).max(1) as f64;
    Some(island_rect(window_rect.left as f64, window_rect.top as f64, window_width, window_height, read_window_state()))
}

type PointerState = (IslandWindowState, bool, bool, Option<(f64, f64)>, Option<IslandOnScreen>);

fn read_pointer(hwnd: Option<HWND>) -> Option<Pointer> {
    let hwnd = hwnd?;
    let window_rect = win32::window::window_rect(hwnd)?;
    let cursor = win32::window::cursor_position()?;
    Some(Pointer {
        left: window_rect.left as f64,
        top: window_rect.top as f64,
        width: (window_rect.right - window_rect.left).max(1) as f64,
        height: (window_rect.bottom - window_rect.top).max(1) as f64,
        cursor_x: cursor.x as f64,
        cursor_y: cursor.y as f64,
    })
}

fn resolve_pointer_state(pointer: Option<Pointer>) -> PointerState {
    let state = read_window_state();
    let Some(pointer) = pointer else {
        return (state, false, false, None, None);
    };
    let inside = super::taskbar::cursor_on_bar_or_panel(
        (pointer.left, pointer.top, pointer.width, pointer.height),
        (pointer.cursor_x, pointer.cursor_y),
        state,
    )
    .unwrap_or_else(|| cursor_on_island(pointer.left, pointer.top, pointer.width, pointer.height, pointer.cursor_x, pointer.cursor_y, state));
    let near = inside || cursor_near_island(pointer.left, pointer.top, pointer.width, pointer.height, pointer.cursor_x, pointer.cursor_y, state);
    let panel = super::taskbar::panel_on_screen((pointer.left, pointer.top, pointer.width, pointer.height), state)
        .unwrap_or_else(|| island_rect(pointer.left, pointer.top, pointer.width, pointer.height, state));
    (state, inside, near, Some((pointer.cursor_x, pointer.cursor_y)), Some(panel))
}
