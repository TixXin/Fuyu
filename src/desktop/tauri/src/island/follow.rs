use std::time::{Duration, Instant};
use tauri::{Emitter, WebviewWindow};

use super::{
    bottom_edge,
    side,
    follow_point::followed_point,
    geometry::{apply_stage_geometry, monitor_at},
    screen,
    state::{mutate_window_state, read_window_state, Edge, IslandMode, IslandWindowState},
    ISLAND_POSITION_CHANGED_EVENT,
};

pub(crate) const ISLAND_POSITION_CLEARED_EVENT: &str = "island-position-cleared";

pub(super) const FOLLOW_INTERVAL: Duration = Duration::from_millis(300);
const SETTLE_POLLS: u32 = 2;
const LAYOUT_COOLDOWN: Duration = Duration::from_secs(2);

#[derive(Default)]
pub(super) struct MonitorFollower {
    pending: Option<(Bounds, u32)>,
    layout: LayoutCooldown,
}

#[derive(Default)]
struct LayoutCooldown {
    known: Option<Vec<Bounds>>,
    until: Option<Instant>,
}

impl LayoutCooldown {
    fn settled(&mut self, layout: Vec<Bounds>, now: Instant) -> bool {
        if self.known.as_ref() != Some(&layout) {
            if self.known.is_some() {
                self.until = Some(now + LAYOUT_COOLDOWN);
            }
            self.known = Some(layout);
        }
        self.until.is_none_or(|until| now >= until)
    }
}

impl MonitorFollower {
    pub(super) fn poll(&mut self, window: &WebviewWindow) {
        if !self.layout.settled(layout(window), Instant::now()) {
            self.pending = None;
            return;
        }
        let state = read_window_state();
        let Some(target) = followed_point(window, state) else {
            self.pending = None;
            return;
        };
        let Some(bounds) = monitor_bounds(window, target) else {
            return;
        };
        if island_bounds(window).is_some_and(|island| island == bounds) {
            self.pending = None;
            return;
        }
        let seen = polls_on(self.pending, bounds);
        self.pending = Some((bounds, seen));
        if seen < SETTLE_POLLS || !may_move(state) {
            return;
        }
        self.pending = None;
        move_to(window, (bounds.0 + bounds.2 / 2, bounds.1 + bounds.3 / 2));
    }

    pub(super) fn reset(&mut self) {
        self.pending = None;
        self.layout = LayoutCooldown::default();
    }
}

type Bounds = (i32, i32, i32, i32);

fn usable(bounds: Bounds) -> bool {
    bounds.2 > 0 && bounds.3 > 0
}

fn layout(window: &WebviewWindow) -> Vec<Bounds> {
    let monitors = window.available_monitors().unwrap_or_default();
    sorted_layout(monitors.iter().map(|monitor| {
        let (position, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
        (position.x, position.y, size.width as i32, size.height as i32)
    }))
}

fn sorted_layout(bounds: impl IntoIterator<Item = Bounds>) -> Vec<Bounds> {
    let mut layout: Vec<Bounds> = bounds.into_iter().filter(|bounds| usable(*bounds)).collect();
    layout.sort_unstable();
    layout
}

fn polls_on(pending: Option<(Bounds, u32)>, bounds: Bounds) -> u32 {
    match pending {
        Some((known, polls)) if known == bounds => polls + 1,
        _ => 1,
    }
}

pub(super) fn may_move(state: IslandWindowState) -> bool {
    matches!(state.mode, IslandMode::Collapsed) && !state.is_dragging
}

fn monitor_bounds(window: &WebviewWindow, point: (i32, i32)) -> Option<Bounds> {
    let monitor = monitor_at(window, point).ok().flatten()?;
    let (position, size) = (screen::monitor_origin(&monitor), screen::monitor_size(&monitor));
    Some((position.x, position.y, size.width as i32, size.height as i32)).filter(|bounds| usable(*bounds))
}

fn island_bounds(window: &WebviewWindow) -> Option<Bounds> {
    let position = screen::window_position(window).ok()?;
    let size = screen::window_size(window).ok()?;
    monitor_bounds(window, (position.x + size.width as i32 / 2, position.y + size.height as i32 / 2))
}

fn move_to(window: &WebviewWindow, point: (i32, i32)) {
    let current = read_window_state();
    let along = current.placed_position().and_then(side::stored_side).map_or(0.5, |(_, along)| along);
    let placed = monitor_at(window, point).ok().flatten().and_then(|monitor| match current.attached_edge {
        Some(Edge::Bottom) => Some(super::taskbar::keep_flag(current.placed_position(), bottom_edge::placed_on(&monitor))),
        Some(edge @ (Edge::Left | Edge::Right)) => side::placed_on(window, &monitor, edge, along, current),
        _ => None,
    });
    let mut had_dragged_position = false;
    let state = mutate_window_state(|state| {
        had_dragged_position = state.custom_position.is_some();
        state.custom_position = placed;
        state.position_hydrated = true;
        state.followed_monitor = Some(point);
        *state
    });
    match placed {
        Some(position) => {
            let _ = window.emit(ISLAND_POSITION_CHANGED_EVENT, super::geometry::nominal_position(window, position));
        }
        None if had_dragged_position => {
            let _ = window.emit(ISLAND_POSITION_CLEARED_EVENT, ());
        }
        None => {}
    }
    if let Err(error) = apply_stage_geometry(window, state, false) {
        eprintln!("Failed to move the island to another monitor: {error}");
    }
}

#[cfg(test)]
mod tests {
    use super::{polls_on, sorted_layout, LayoutCooldown, LAYOUT_COOLDOWN};
    use std::time::{Duration, Instant};

    #[test]
    fn a_display_counts_only_while_the_point_stays_on_it() {
        let external = (1710, -200, 2560, 1440);
        assert_eq!(polls_on(None, external), 1);
        assert_eq!(polls_on(Some((external, 1)), external), 2);
        assert_eq!(polls_on(Some(((0, 0, 1710, 1107), 3)), external), 1);
    }

    #[test]
    fn displays_without_an_area_are_left_out_and_order_does_not_matter() {
        let built_in = (0, 0, 1710, 1107);
        let external = (1710, -200, 2560, 1440);
        assert_eq!(sorted_layout([external, (0, 0, 0, 1080), built_in, (3000, 0, 1920, 0)]), vec![built_in, external]);
        assert_eq!(sorted_layout([built_in, external]), sorted_layout([external, built_in]));
    }

    #[test]
    fn following_waits_two_seconds_after_the_layout_changes() {
        let start = Instant::now();
        let one = vec![(0, 0, 1920, 1080)];
        let two = vec![(0, 0, 1920, 1080), (1920, 0, 2560, 1440)];
        let mut cooldown = LayoutCooldown::default();
        assert!(cooldown.settled(one.clone(), start));
        assert!(cooldown.settled(one.clone(), start + Duration::from_millis(300)));
        assert!(!cooldown.settled(two.clone(), start + Duration::from_millis(600)));
        assert!(!cooldown.settled(two.clone(), start + Duration::from_millis(600) + LAYOUT_COOLDOWN - Duration::from_millis(1)));
        assert!(cooldown.settled(two.clone(), start + Duration::from_millis(600) + LAYOUT_COOLDOWN));
        assert!(!cooldown.settled(one, start + Duration::from_secs(5)));
    }
}
