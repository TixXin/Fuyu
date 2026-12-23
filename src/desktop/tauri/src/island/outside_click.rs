use std::{
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::Duration,
};

use tauri::AppHandle;
use windows::Win32::Foundation::{HWND, POINT, RECT};

use super::{
    geometry::cursor_on_island,
    main_window,
    state::{read_window_state, IslandMode, IslandWindowState},
    taskbar,
};
use crate::win32;

const OUTSIDE_CLICK_EVENT: &str = "island-outside-click";
const POLL_INTERVAL: Duration = Duration::from_millis(40);
const MAX_UNUSED_WATCH: Duration = Duration::from_secs(120);

static GENERATION: AtomicU64 = AtomicU64::new(0);

pub(super) fn pressed_outside(was_down: bool, is_down: bool, cursor: POINT, stage: RECT, state: IslandWindowState) -> bool {
    !was_down && is_down && !on_island(cursor, stage, state)
}

fn on_island(cursor: POINT, stage: RECT, state: IslandWindowState) -> bool {
    let (left, top) = (f64::from(stage.left), f64::from(stage.top));
    let (width, height) = (f64::from((stage.right - stage.left).max(1)), f64::from((stage.bottom - stage.top).max(1)));
    let (x, y) = (f64::from(cursor.x), f64::from(cursor.y));
    taskbar::cursor_on_bar_or_panel((left, top, width, height), (x, y), state)
        .unwrap_or_else(|| cursor_on_island(left, top, width, height, x, y, state))
}

#[derive(Default)]
struct UnusedWatch {
    polls: u128,
}

impl UnusedWatch {
    fn is_over(&mut self, state: IslandWindowState) -> bool {
        self.polls = if matches!(state.mode, IslandMode::Expanded) { 0 } else { self.polls + 1 };
        self.polls > MAX_UNUSED_WATCH.as_millis() / POLL_INTERVAL.as_millis()
    }
}

#[tauri::command]
pub async fn set_island_outside_click_watch(app: AppHandle, watch: bool) -> Result<(), String> {
    let generation = GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    if !watch {
        return Ok(());
    }
    let window = main_window(&app)?.hwnd().map_err(|error| error.to_string())?;
    let window = window.0 as isize;
    thread::Builder::new()
        .name("island-outside-click".into())
        .spawn(move || watch_presses(&app, HWND(window as *mut _), generation))
        .map(|_| ())
        .map_err(|error| error.to_string())
}

fn watch_presses(app: &AppHandle, window: HWND, generation: u64) {
    let mut was_down = win32::input::is_any_button_down();
    let mut unused = UnusedWatch::default();
    loop {
        thread::sleep(POLL_INTERVAL);
        let state = read_window_state();
        if GENERATION.load(Ordering::SeqCst) != generation || unused.is_over(state) {
            return;
        }
        let is_down = win32::input::is_any_button_down();
        let outside = match (win32::window::cursor_position(), win32::window::window_rect(window)) {
            (Some(cursor), Some(stage)) => pressed_outside(was_down, is_down, cursor, stage, state),
            _ => false,
        };
        was_down = is_down;
        if outside {
            let _ = crate::island::entry::tell(app, OUTSIDE_CLICK_EVENT, ());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STAGE: RECT = RECT { left: 100, top: 0, right: 920, bottom: 460 };

    fn card() -> IslandWindowState {
        IslandWindowState {
            mode: IslandMode::Expanded,
            expanded_width: 400.0,
            expanded_height: 200.0,
            expanded_scale: 1.0,
            stage_logical_width: 820.0,
            ..IslandWindowState::default()
        }
    }

    #[test]
    fn only_a_new_press_outside_the_card_counts() {
        let outside = POINT { x: 50, y: 50 };
        let inside = POINT { x: 510, y: 50 };
        assert!(pressed_outside(false, true, outside, STAGE, card()));
        assert!(!pressed_outside(false, true, inside, STAGE, card()));
        assert!(!pressed_outside(true, true, outside, STAGE, card()), "a held button is no new press");
        assert!(!pressed_outside(true, false, outside, STAGE, card()), "letting go is no press");
    }

    #[test]
    fn a_press_beside_or_below_the_card_is_outside_though_the_window_reaches_there() {
        for (x, y) in [(309, 100), (711, 100), (510, 201), (150, 400)] {
            assert!(pressed_outside(false, true, POINT { x, y }, STAGE, card()), "({x}, {y})");
        }
        for (x, y) in [(311, 100), (709, 100), (510, 199)] {
            assert!(!pressed_outside(false, true, POINT { x, y }, STAGE, card()), "({x}, {y})");
        }
    }

    #[test]
    fn the_watch_lasts_as_long_as_the_card_is_open() {
        let two_minutes = 120_000 / 40;
        let mut watch = UnusedWatch::default();
        assert!((0..two_minutes * 5).all(|_| !watch.is_over(card())));
        let closed = IslandWindowState { mode: IslandMode::Collapsed, ..card() };
        assert!((0..two_minutes).all(|_| !watch.is_over(closed)));
        assert!(watch.is_over(closed));
    }
}
