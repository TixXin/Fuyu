use tauri::{Monitor, WebviewWindow};

use super::geometry::{island_rect, IslandOnScreen};
use super::screen;
use super::side::{full_rect, Rect};
use super::state::{read_window_state, IslandWindowState};

pub(crate) fn island_monitor(window: &WebviewWindow) -> Option<Monitor> {
    let mut monitors = window.available_monitors().ok()?;
    let frames: Vec<Rect> = monitors.iter().map(full_rect).collect();
    let position = screen::window_position(window).ok()?;
    let size = screen::window_size(window).ok()?;
    let stage = (position.x, position.y, size.width as i32, size.height as i32);
    match shows_most(stage, read_window_state(), &frames) {
        Some(index) => Some(monitors.swap_remove(index)),
        None => window.current_monitor().ok().flatten(),
    }
}

fn shows_most((left, top, width, height): Rect, state: IslandWindowState, frames: &[Rect]) -> Option<usize> {
    let island = island_rect(f64::from(left), f64::from(top), f64::from(width.max(1)), f64::from(height.max(1)), state);
    let mut most = None;
    for (index, &frame) in frames.iter().enumerate() {
        let shown = shown_area(island, frame);
        if shown > most.map_or(0.0, |(_, area)| area) {
            most = Some((index, shown));
        }
    }
    most.map(|(index, _)| index)
}

fn shown_area(island: IslandOnScreen, (left, top, width, height): Rect) -> f64 {
    let across = (island.left + island.width).min(f64::from(left + width)) - island.left.max(f64::from(left));
    let down = (island.top + island.height).min(f64::from(top + height)) - island.top.max(f64::from(top));
    across.max(0.0) * down.max(0.0)
}

#[cfg(test)]
mod tests {
    use super::shows_most;
    use crate::island::side::{island_height, stage_position, Rect};
    use crate::island::state::{Edge, IslandMode, IslandWindowState};

    const STAGE: (i32, i32) = (820, 460);
    const UPPER: Rect = (0, 0, 1920, 1080);
    const LOWER: Rect = (0, 1080, 1920, 1080);
    const RIGHT: Rect = (1920, 0, 1920, 1080);

    fn on_the_side(along: f64, is_tucked: bool) -> (Rect, IslandWindowState) {
        let state = IslandWindowState {
            mode: IslandMode::Collapsed,
            attached_edge: Some(Edge::Left),
            is_tucked,
            side_column_height: 320.0,
            stage_logical_width: f64::from(STAGE.0),
            ..IslandWindowState::default()
        };
        let (left, top) = stage_position(Edge::Left, along, UPPER, STAGE.0, island_height(state, 1.0));
        ((left, top, STAGE.0, STAGE.1), state)
    }

    #[test]
    fn an_island_low_on_a_side_is_on_the_screen_it_shows_on() {
        let (stage, state) = on_the_side(0.95, true);
        assert!(stage.1 + stage.3 / 2 > UPPER.3, "the middle of the stage hangs below the screen");
        assert_eq!(shows_most(stage, state, &[UPPER]), Some(0));
        assert_eq!(shows_most(stage, state, &[LOWER, RIGHT, UPPER]), Some(2));
    }

    #[test]
    fn an_island_halfway_up_a_side_keeps_its_screen() {
        for is_tucked in [false, true] {
            let (stage, state) = on_the_side(0.5, is_tucked);
            assert_eq!(shows_most(stage, state, &[RIGHT, UPPER, LOWER]), Some(1));
        }
    }

    #[test]
    fn an_island_across_two_screens_is_on_the_one_that_shows_more_of_it() {
        let state = IslandWindowState { stage_logical_width: f64::from(STAGE.0), ..IslandWindowState::default() };
        let stage = |center: i32| (center - STAGE.0 / 2, 0, STAGE.0, STAGE.1);
        assert_eq!(shows_most(stage(1900), state, &[UPPER, RIGHT]), Some(0));
        assert_eq!(shows_most(stage(1940), state, &[UPPER, RIGHT]), Some(1));
    }

    #[test]
    fn an_island_on_no_screen_has_none() {
        let state = IslandWindowState { stage_logical_width: f64::from(STAGE.0), ..IslandWindowState::default() };
        assert_eq!(shows_most((9000, 9000, STAGE.0, STAGE.1), state, &[UPPER, LOWER]), None);
    }
}
