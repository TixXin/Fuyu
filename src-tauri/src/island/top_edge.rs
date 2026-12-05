use tauri::{AppHandle, Emitter, Monitor, PhysicalPosition, WebviewWindow};

use super::edge;
use super::geometry::{
    apply_stage_geometry, monitor_at, monitor_for_island_position, work_area_top_inset, COLLAPSED_ISLAND_HEIGHT, stage_width,
};
use super::side::{full_rect, Rect};
use super::screen;
use super::state::{mutate_window_state, read_window_state, Edge, IslandPosition, IslandWindowState, MonitorFollow};

pub(crate) const TOP_ATTACHMENT_CHANGED_EVENT: &str = "island-top-attachment-changed";
const POSITION_CLEARED_EVENT: &str = "island-position-cleared";
const SNAP_DISTANCE: f64 = 16.0;
const HOME_DISTANCE: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct TopEdge {
    pub(super) y: i32,
    pub(super) reach: i32,
}

impl TopEdge {
    pub(super) fn new(monitor_top: i32, work_top: i32, flush_with_screen: bool) -> Self {
        let work_top = monitor_top + work_area_top_inset(monitor_top, work_top);
        if flush_with_screen {
            Self { y: monitor_top, reach: work_top }
        } else {
            Self { y: work_top, reach: work_top }
        }
    }

    pub(super) fn near(self, y: f64, snap: f64) -> bool {
        y <= f64::from(self.reach) + snap
    }
}

pub(super) fn flush_with_screen(under_menu_bar: bool) -> bool {
    !under_menu_bar
}

pub(super) fn top_edge_at(monitor_top: i32, work_top: i32, under_menu_bar: bool) -> TopEdge {
    TopEdge::new(monitor_top, work_top, flush_with_screen(under_menu_bar))
}

pub(super) fn top_edge(monitor: &Monitor, under_menu_bar: bool) -> TopEdge {
    top_edge_at(screen::monitor_origin(monitor).y, screen::monitor_work_top(monitor), under_menu_bar)
}

pub(super) fn has_top_inset(monitor_top: i32, work_top: i32) -> bool {
    work_area_top_inset(monitor_top, work_top) > 0
}

pub(crate) fn any_monitor_has_top_inset(app: &AppHandle) -> bool {
    app.available_monitors()
        .unwrap_or_default()
        .iter()
        .any(|monitor| has_top_inset(screen::monitor_origin(monitor).y, screen::monitor_work_top(monitor)))
}

pub(super) fn follow_top_edge(position: IslandPosition, previous_top: TopEdge, next_top: TopEdge) -> Option<IslandPosition> {
    (position.edge.is_none() && !position.taskbar && position.y == previous_top.y && previous_top.y != next_top.y)
        .then_some(IslandPosition::at(position.x, next_top.y))
}

pub(crate) fn realign_custom_position(
    window: &WebviewWindow,
    previous: IslandWindowState,
    next: IslandWindowState,
) -> IslandWindowState {
    let Some(position) = next.custom_position else {
        return next;
    };
    let Some(monitor) = monitor_for_drop(window, position) else {
        return next;
    };
    let previous_top = top_edge(&monitor, super::notch::under_menu_bar(window, &monitor, previous));
    let next_top = top_edge(&monitor, super::notch::under_menu_bar(window, &monitor, next));
    let Some(moved) = follow_top_edge(position, previous_top, next_top) else {
        return next;
    };
    let updated = mutate_window_state(|state| {
        if state.custom_position == Some(position) {
            state.custom_position = Some(moved);
        }
        *state
    });
    let _ = window.emit(super::ISLAND_POSITION_CHANGED_EVENT, super::geometry::nominal_position(window, moved));
    updated
}

pub(super) fn screen_below((x, y): (f64, f64), screens: &[Rect]) -> Option<usize> {
    screens
        .iter()
        .enumerate()
        .filter(|(_, &(left, top, width, _))| x >= f64::from(left) && x < f64::from(left + width) && y < f64::from(top))
        .min_by_key(|(_, &(_, top, _, _))| top)
        .map(|(index, _)| index)
}

pub(super) fn monitor_below(window: &WebviewWindow, point: (f64, f64)) -> Option<Monitor> {
    let monitors = window.available_monitors().ok()?;
    let screens: Vec<Rect> = monitors.iter().map(full_rect).collect();
    let index = screen_below(point, &screens)?;
    monitors.into_iter().nth(index)
}

fn monitor_for_drop(window: &WebviewWindow, position: IslandPosition) -> Option<Monitor> {
    if let Ok(Some(monitor)) = monitor_for_island_position(window, position) {
        return Some(monitor);
    }
    let scale = screen::window_scale(window).unwrap_or(1.0);
    let centre = (f64::from(position.x) + stage_width() * scale / 2.0, f64::from(position.y) + COLLAPSED_ISLAND_HEIGHT * scale / 2.0);
    monitor_below(window, centre)
}

pub(crate) fn is_attached() -> bool {
    edge::attached() == Some(Edge::Top)
}

pub(crate) fn sync_from_stage(window: &WebviewWindow, state: IslandWindowState, top: i32) {
    set_attached(
        window,
        is_top_attached(state.custom_position, state.margin_y, top),
    );
}

pub(crate) fn snap_to_top(window: &WebviewWindow, position: IslandPosition) -> IslandPosition {
    let Some(monitor) = monitor_for_drop(window, position) else {
        set_attached(window, false);
        return position;
    };
    let top = top_edge(&monitor, super::notch::under_menu_bar(window, &monitor, read_window_state()));
    let scale = screen::monitor_scale(&monitor);
    let snapped = IslandPosition::at(position.x, snapped_y(position.y, top, SNAP_DISTANCE * scale));

    if snapped.y == top.y && cfg!(target_os = "macos") && is_home_monitor(window, &monitor) {
        let (left, width) = (screen::monitor_origin(&monitor).x, screen::monitor_size(&monitor).width as i32);
        if near_home(snapped.x, stage_width() * scale, (left, width), HOME_DISTANCE * scale) {
            go_home(window);
            return snapped;
        }
    }

    if snapped != position {
        if let Err(error) = screen::set_window_position(window, PhysicalPosition::new(snapped.x, snapped.y)) {
            eprintln!("Failed to snap island to the top edge: {error}");
            set_attached(window, position.y == top.y);
            return position;
        }
    }

    set_attached(window, snapped.y == top.y);
    snapped
}

fn is_home_monitor(window: &WebviewWindow, monitor: &Monitor) -> bool {
    let state = read_window_state();
    let followed = match state.monitor_follow {
        MonitorFollow::Primary => None,
        _ => state.followed_monitor.and_then(|point| monitor_at(window, point).ok().flatten()),
    };
    let home = followed.or_else(|| window.primary_monitor().ok().flatten());
    home.is_some_and(|home| full_rect(&home) == full_rect(monitor))
}

fn go_home(window: &WebviewWindow) {
    let state = mutate_window_state(|state| {
        state.custom_position = None;
        state.out_at_top = false;
        state.is_dragging = false;
        *state
    });
    let _ = window.emit(POSITION_CLEARED_EVENT, ());
    if let Err(error) = apply_stage_geometry(window, state, true) {
        eprintln!("Failed to return the island to the top centre: {error}");
    }
}

pub(crate) fn set_attached(window: &WebviewWindow, attached: bool) {
    edge::set_attached(window, attached.then_some(Edge::Top));
}

fn is_top_attached(custom_position: Option<IslandPosition>, margin_y: f64, top: i32) -> bool {
    match custom_position {
        Some(position) => position.y == top,
        None => margin_y <= 0.0,
    }
}

pub(super) fn snapped_y(y: i32, top: TopEdge, snap: f64) -> i32 {
    if top.near(f64::from(y), snap) {
        top.y
    } else {
        y
    }
}

pub(super) fn near_home(stage_x: i32, stage_width: f64, (monitor_left, monitor_width): (i32, i32), distance: f64) -> bool {
    let island_centre = f64::from(stage_x) + stage_width / 2.0;
    let screen_centre = f64::from(monitor_left) + f64::from(monitor_width) / 2.0;
    (island_centre - screen_centre).abs() <= distance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_position_is_attached_only_without_a_margin() {
        assert!(is_top_attached(None, 0.0, 0));
        assert!(is_top_attached(None, 0.0, 48));
        assert!(!is_top_attached(None, 12.0, 0));
    }

    #[test]
    fn custom_position_is_attached_only_when_flush_with_the_top() {
        let at = |y| Some(IslandPosition::at(420, y));
        assert!(is_top_attached(at(0), 0.0, 0));
        assert!(is_top_attached(at(0), 40.0, 0));
        assert!(is_top_attached(at(-1080), 0.0, -1080));
        assert!(is_top_attached(at(48), 0.0, 48));
        assert!(!is_top_attached(at(1), 0.0, 0));
        assert!(!is_top_attached(at(180), 0.0, 0));
        assert!(!is_top_attached(at(0), 0.0, 48));
    }

    #[test]
    fn drops_near_the_top_snap_flush_and_others_stay() {
        let at = |top| TopEdge::new(top, top, false);
        assert_eq!(snapped_y(0, at(0), 16.0), 0);
        assert_eq!(snapped_y(16, at(0), 16.0), 0);
        assert_eq!(snapped_y(-16, at(0), 16.0), 0);
        assert_eq!(snapped_y(17, at(0), 16.0), 17);
        assert_eq!(snapped_y(-1070, at(-1080), 24.0), -1080);
        assert_eq!(snapped_y(60, at(48), 24.0), 48);
        assert_eq!(snapped_y(300, at(48), 24.0), 300);
    }

    #[test]
    fn the_top_edge_is_the_screen_top_over_the_menu_bar_and_the_work_area_under_it() {
        assert!(flush_with_screen(false));
        assert!(!flush_with_screen(true));
        assert_eq!(top_edge_at(0, 37, false), TopEdge { y: 0, reach: 37 });
        assert_eq!(top_edge_at(0, 37, true), TopEdge { y: 37, reach: 37 });
        assert_eq!(top_edge_at(0, 48, false), TopEdge { y: 0, reach: 48 });
        assert_eq!(top_edge_at(0, 48, true), TopEdge { y: 48, reach: 48 });
        assert_eq!(top_edge_at(-1080, -1055, false), TopEdge { y: -1080, reach: -1055 });
        assert_eq!(top_edge_at(0, 0, false), TopEdge { y: 0, reach: 0 });
        assert_eq!(top_edge_at(100, 40, true), TopEdge { y: 100, reach: 100 });
        assert!(has_top_inset(0, 48));
        assert!(has_top_inset(-1080, -1044));
        assert!(!has_top_inset(0, 0));
        assert!(!has_top_inset(-1080, -1080));
        assert!(!has_top_inset(0, -10));
    }

    #[test]
    fn top_attached_custom_positions_follow_menu_bar_placement_changes() {
        let over = top_edge_at(0, 48, false);
        let under = top_edge_at(0, 48, true);
        assert_eq!(follow_top_edge(IslandPosition::at(550, 48), under, over), Some(IslandPosition::at(550, 0)));
        assert_eq!(follow_top_edge(IslandPosition::at(550, 0), over, under), Some(IslandPosition::at(550, 48)));
        assert_eq!(follow_top_edge(IslandPosition::at(550, 0), under, over), None);
        assert_eq!(follow_top_edge(IslandPosition::at(420, 180), under, over), None);
        assert_eq!(follow_top_edge(IslandPosition::at(550, 0), top_edge_at(0, 0, true), top_edge_at(0, 0, false)), None);
        let side = IslandPosition { x: 0, y: 48, edge: Some(Edge::Left), along: Some(0.5), taskbar: false };
        assert_eq!(follow_top_edge(side, under, over), None);
        let taskbar = IslandPosition { x: 550, y: 48, edge: Some(Edge::Bottom), along: None, taskbar: true };
        assert_eq!(follow_top_edge(taskbar, under, over), None);
    }

    #[test]
    fn over_the_menu_bar_a_drop_at_its_lower_edge_still_snaps_to_the_screen_top() {
        let over = TopEdge::new(0, 37, true);
        assert_eq!(snapped_y(37, over, 16.0), 0);
        assert_eq!(snapped_y(53, over, 16.0), 0);
        assert_eq!(snapped_y(54, over, 16.0), 54);
        assert_eq!(snapped_y(12, over, 16.0), 0);
        let under = TopEdge::new(0, 37, false);
        assert_eq!(snapped_y(37, under, 16.0), 37);
        assert_eq!(snapped_y(22, under, 16.0), 37);
        assert_eq!(snapped_y(54, under, 16.0), 54);
    }

    #[test]
    fn a_drop_anywhere_above_the_top_edge_snaps_back_to_it() {
        let flat = TopEdge::new(0, 0, false);
        assert_eq!(snapped_y(-17, flat, 16.0), 0);
        assert_eq!(snapped_y(-400, flat, 16.0), 0);
        let under = TopEdge::new(0, 37, false);
        assert_eq!(snapped_y(0, under, 16.0), 37);
        assert_eq!(snapped_y(-30, under, 16.0), 37);
        assert_eq!(snapped_y(-30, TopEdge::new(0, 37, true), 16.0), 0);
        assert_eq!(snapped_y(10, TopEdge::new(0, 48, false), 16.0), 48);
        let upper = TopEdge::new(-1080, -1080, false);
        assert_eq!(snapped_y(-1200, upper, 16.0), -1080);
        assert_eq!(snapped_y(-1063, upper, 16.0), -1063);
    }

    #[test]
    fn an_island_dropped_off_the_top_belongs_to_the_nearest_screen_under_it() {
        let stacked: [Rect; 2] = [(0, 0, 1920, 1080), (0, -1080, 1920, 1080)];
        assert_eq!(screen_below((960.0, -1200.0), &stacked), Some(1));
        assert_eq!(screen_below((960.0, -20.0), &stacked), Some(0));
        assert_eq!(screen_below((960.0, 500.0), &stacked), None);
        let side_by_side: [Rect; 2] = [(0, 0, 1710, 1112), (1710, -200, 2560, 1440)];
        assert_eq!(screen_below((800.0, -50.0), &side_by_side), Some(0));
        assert_eq!(screen_below((2000.0, -250.0), &side_by_side), Some(1));
        assert_eq!(screen_below((5000.0, -50.0), &side_by_side), None);
    }

    #[test]
    fn a_drop_within_forty_points_of_the_centre_goes_home() {
        let screen = (0, 1710);
        assert!(near_home(445, 820.0, screen, 40.0));
        assert!(near_home(485, 820.0, screen, 40.0));
        assert!(near_home(405, 820.0, screen, 40.0));
        assert!(!near_home(486, 820.0, screen, 40.0));
        assert!(!near_home(404, 820.0, screen, 40.0));
        assert!(!near_home(0, 820.0, screen, 40.0));
        assert!(near_home(-1920 + 550, 820.0, (-1920, 1920), 40.0));
        assert!(!near_home(445, 820.0, (-1920, 1920), 40.0));
        assert!(near_home(1890, 1640.0, (1000, 3420), 80.0));
    }
}
