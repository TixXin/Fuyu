use std::sync::{Mutex, PoisonError};
use tauri::{PhysicalPosition, WebviewWindow};
use windows::Win32::Foundation::HWND;

use super::{
    state::{window_state, Edge},
    top_edge,
};
use crate::win32::{window, window_position_guard};

static INTENDED_POSITION: Mutex<Option<(i32, i32)>> = Mutex::new(None);

#[derive(Clone, Copy, Debug)]
struct MoveContext {
    current_top: i32,
    monitor_top: i32,
    work_top: i32,
    flush_with_screen: bool,
    is_dragging: bool,
    top_anchored: bool,
    intended: Option<(i32, i32)>,
    next_pos: (i32, i32),
}

pub(crate) fn record_intended(position: PhysicalPosition<i32>) {
    *INTENDED_POSITION.lock().unwrap_or_else(PoisonError::into_inner) = Some((position.x, position.y));
}

pub(crate) fn install(window: &WebviewWindow) -> Result<(), String> {
    let hwnd = window.hwnd().map_err(|error| error.to_string())?;
    window_position_guard::install(hwnd, should_block_window_move, super::screen_watch::screens_changed)
}

fn should_block_external_move(ctx: MoveContext) -> bool {
    if !ctx.flush_with_screen || ctx.is_dragging || !ctx.top_anchored || ctx.work_top <= ctx.monitor_top {
        return false;
    }
    let Some(intended) = ctx.intended else {
        return false;
    };
    if intended == ctx.next_pos || intended.1 >= ctx.work_top || ctx.current_top >= ctx.work_top {
        return false;
    }
    ctx.next_pos.1 >= ctx.work_top
}

fn should_block_window_move(hwnd: HWND, x: i32, y: i32) -> bool {
    if !window::is_visible(hwnd) || window::is_minimized(hwnd) {
        return false;
    }
    let Some(current) = window::window_rect(hwnd) else {
        return false;
    };
    let Some((monitor, work)) = window::monitor_rects(hwnd) else {
        return false;
    };
    let Ok(state_guard) = window_state().try_lock() else {
        return false;
    };
    let state = *state_guard;
    drop(state_guard);
    let intended = *INTENDED_POSITION.lock().unwrap_or_else(PoisonError::into_inner);
    let top_anchored = state.side().is_none()
        && state.attached_edge != Some(Edge::Bottom)
        && !super::taskbar::wanted(state);
    should_block_external_move(MoveContext {
        current_top: current.top,
        monitor_top: monitor.top,
        work_top: work.top,
        flush_with_screen: top_edge::flush_with_screen(state.under_menu_bar),
        is_dragging: state.is_dragging,
        top_anchored,
        intended,
        next_pos: (x, y),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flush_context() -> MoveContext {
        MoveContext {
            current_top: 0,
            monitor_top: 0,
            work_top: 48,
            flush_with_screen: true,
            is_dragging: false,
            top_anchored: true,
            intended: Some((553, 0)),
            next_pos: (553, 48),
        }
    }

    #[test]
    fn external_push_below_top_bar_is_blocked_for_flush_and_tucked_island() {
        assert!(should_block_external_move(flush_context()));
        assert!(should_block_external_move(MoveContext {
            current_top: -76,
            intended: Some((553, -76)),
            next_pos: (553, 48),
            ..flush_context()
        }));
    }

    #[test]
    fn internal_slides_and_explicit_downward_moves_are_allowed() {
        assert!(!should_block_external_move(MoveContext {
            current_top: -76,
            intended: Some((553, 0)),
            next_pos: (553, -40),
            ..flush_context()
        }));
        assert!(!should_block_external_move(MoveContext {
            current_top: 0,
            intended: Some((553, 80)),
            next_pos: (553, 80),
            ..flush_context()
        }));
        assert!(!should_block_external_move(MoveContext {
            current_top: 80,
            intended: Some((553, 0)),
            next_pos: (553, 50),
            ..flush_context()
        }));
    }

    #[test]
    fn dragging_under_menu_bar_non_top_or_flat_work_area_are_not_blocked() {
        assert!(!should_block_external_move(MoveContext { is_dragging: true, ..flush_context() }));
        assert!(!should_block_external_move(MoveContext { flush_with_screen: false, ..flush_context() }));
        assert!(!should_block_external_move(MoveContext { top_anchored: false, ..flush_context() }));
        assert!(!should_block_external_move(MoveContext { work_top: 0, ..flush_context() }));
        assert!(!should_block_external_move(MoveContext { intended: None, ..flush_context() }));
    }

    #[test]
    fn negative_monitor_coordinates_still_block_top_bar_push() {
        let upper = MoveContext {
            current_top: -1080,
            monitor_top: -1080,
            work_top: -1032,
            intended: Some((100, -1080)),
            next_pos: (100, -1032),
            ..flush_context()
        };
        assert!(should_block_external_move(upper));
        assert!(!should_block_external_move(MoveContext { next_pos: (100, -1100), ..upper }));
    }
}
