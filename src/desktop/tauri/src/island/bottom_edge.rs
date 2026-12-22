use serde::Deserialize;
use tauri::{AppHandle, Emitter, Monitor, PhysicalPosition, WebviewWindow};

use super::edge;
use super::geometry::{apply_stage_geometry, island_rect, monitor_at, nominal_position, stage_width, STAGE_WINDOW_HEIGHT};
use super::position_screen::mark_of;
use super::screen;
use super::side::{full_rect, is_outer, Rect};
use super::state::{mutate_window_state, read_window_state, Edge, IslandPosition, IslandWindowState};

pub(crate) const BOTTOM_TUCK_CLIPPED_CHANGED_EVENT: &str = "island-bottom-tuck-clipped-changed";
const SNAP_DISTANCE: f64 = 16.0;

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum DockTarget {
    Top,
    Left,
    Right,
    Bottom,
    Taskbar,
}

pub(super) fn is_bottom(position: IslandPosition) -> bool {
    position.edge == Some(Edge::Bottom)
}

pub(super) fn stage_y((_, work_top, _, work_height): Rect, stage_height: i32, tuck_depth: i32) -> i32 {
    work_top + work_height - stage_height + tuck_depth
}

pub(crate) fn is_tuck_clipped() -> bool {
    read_window_state().bottom_tuck_clipped
}

pub(super) fn is_outer_monitor(window: &WebviewWindow, monitor: &Monitor) -> bool {
    let monitors: Vec<Rect> = window
        .available_monitors()
        .map(|list| list.iter().map(full_rect).collect())
        .unwrap_or_default();
    is_outer(Edge::Bottom, full_rect(monitor), &monitors)
}

pub(super) fn set_tuck_clipped(window: &WebviewWindow, clipped: bool) {
    let mut previous = false;
    mutate_window_state(|state| {
        previous = state.bottom_tuck_clipped;
        state.bottom_tuck_clipped = clipped;
        *state
    });
    if previous != clipped {
        let _ = window.emit(BOTTOM_TUCK_CLIPPED_CHANGED_EVENT, clipped);
    }
}

pub(super) fn tuck_depth(is_tucked: bool, tucked_top_offset: i32, bottom_is_outer: bool) -> i32 {
    if is_tucked && bottom_is_outer {
        -tucked_top_offset
    } else {
        0
    }
}

pub(super) fn near_bottom(island_bottom: f64, (_, work_top, _, work_height): Rect, snap: f64) -> bool {
    island_bottom >= (work_top + work_height) as f64 - snap
}

pub(super) fn window_height(window: &WebviewWindow) -> f64 {
    screen::window_size(window).map_or(0.0, |size| f64::from(size.height))
}

pub(super) fn placed_on(monitor: &Monitor) -> IslandPosition {
    let scale = screen::monitor_scale(monitor);
    let (origin, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
    let stage_width = (stage_width() * scale).round() as i32;
    let x = origin.x + (size.width as i32 - stage_width) / 2;
    let y = stage_y(screen::monitor_work_rect(monitor), (STAGE_WINDOW_HEIGHT * scale).round() as i32, 0);
    IslandPosition { x, y, edge: Some(Edge::Bottom), along: None, taskbar: false, screen: Some(mark_of(monitor)) }
}

pub(super) fn snap(window: &WebviewWindow, position: IslandPosition, state: IslandWindowState) -> Option<IslandPosition> {
    let size = screen::window_size(window).ok()?;
    let (width, height) = (f64::from(size.width), f64::from(size.height));
    let rect = island_rect(f64::from(position.x), f64::from(position.y), width, height, state);
    let center = ((rect.left + rect.width / 2.0).round() as i32, (rect.top + rect.height / 2.0).round() as i32);
    let monitor = monitor_at(window, center).ok().flatten()?;
    let work = screen::monitor_work_rect(&monitor);
    let scale = screen::monitor_scale(&monitor);
    if !near_bottom(rect.top + rect.height, work, SNAP_DISTANCE * scale) {
        return None;
    }
    let y = stage_y(work, height.round() as i32, 0);
    if y != position.y {
        if let Err(error) = screen::set_window_position(window, PhysicalPosition::new(position.x, y)) {
            eprintln!("Failed to snap island to the bottom edge: {error}");
            return None;
        }
    }
    edge::set_attached(window, Some(Edge::Bottom));
    set_tuck_clipped(window, !is_outer_monitor(window, &monitor));
    let nominal_y = stage_y(work, (STAGE_WINDOW_HEIGHT * scale).round() as i32, 0);
    Some(IslandPosition { x: position.x, y: nominal_y, edge: Some(Edge::Bottom), along: None, taskbar: false, screen: Some(mark_of(&monitor)) })
}

pub(super) fn leave(window: &WebviewWindow, position: IslandPosition, state: IslandWindowState) -> IslandPosition {
    let size = screen::window_size(window).map_or((0.0, 0.0), |size| (f64::from(size.width), f64::from(size.height)));
    let y = island_rect(f64::from(position.x), f64::from(position.y), size.0, size.1, state).top.round() as i32;
    edge::set_attached(window, None);
    set_tuck_clipped(window, false);
    if y != position.y {
        if let Err(error) = screen::set_window_position(window, PhysicalPosition::new(position.x, y)) {
            eprintln!("Failed to move island off the bottom edge: {error}");
            return position;
        }
    }
    IslandPosition::at(position.x, y)
}

#[cfg(debug_assertions)]
pub(crate) fn dock_to(app: &AppHandle, edge: &str) -> Result<(), String> {
    match edge {
        "top" => super::reset_island_position(app.clone()),
        "bottom" => set_island_edge(app.clone(), DockTarget::Bottom),
        "left" => set_island_edge(app.clone(), DockTarget::Left),
        "right" => set_island_edge(app.clone(), DockTarget::Right),
        "taskbar" => set_island_edge(app.clone(), DockTarget::Taskbar),
        _ => Err(format!("Unknown island edge: {edge}")),
    }
}

#[tauri::command]
pub fn set_island_edge(app: AppHandle, edge: DockTarget) -> Result<(), String> {
    let window = super::main_window(&app)?;
    let current = window.current_monitor().map_err(|error| error.to_string())?;
    let monitor = match current {
        Some(monitor) => monitor,
        None => window
            .primary_monitor()
            .map_err(|error| error.to_string())?
            .ok_or_else(|| "No monitor is available for island positioning.".to_string())?,
    };
    let position = match edge {
        DockTarget::Bottom => placed_on(&monitor),
        DockTarget::Taskbar if super::taskbar::supported() => IslandPosition { taskbar: true, ..placed_on(&monitor) },
        DockTarget::Left => super::side::placed_on(&window, &monitor, Edge::Left, 0.5, read_window_state())
            .ok_or_else(|| "This side of the screen touches another monitor.".to_string())?,
        DockTarget::Right => super::side::placed_on(&window, &monitor, Edge::Right, 0.5, read_window_state())
            .ok_or_else(|| "This side of the screen touches another monitor.".to_string())?,
        DockTarget::Top | DockTarget::Taskbar => return Err(format!("Unsupported island edge: {edge:?}")),
    };
    let state = mutate_window_state(|state| {
        state.custom_position = Some(position);
        state.out_at_top = false;
        state.position_hydrated = true;
        *state
    });
    apply_stage_geometry(&window, state, false)?;
    let placed = read_window_state().placed_position().unwrap_or(position);
    let _ = window.emit(super::ISLAND_POSITION_CHANGED_EVENT, nominal_position(&window, placed));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: Rect = (0, 0, 1920, 1040);

    #[test]
    fn the_stage_sits_on_the_bottom_of_the_work_area_and_tucks_below_it() {
        assert_eq!(stage_y(WORK, 460, 0), 580);
        assert_eq!(stage_y((0, 48, 1920, 1032), 460, 0), 620);
        assert_eq!(stage_y(WORK, 460, 24), 604);
        assert_eq!(stage_y((-1920, -1080, 1920, 1032), 920, 0), -968);
        assert_eq!(tuck_depth(true, -28, true), 28);
        assert_eq!(tuck_depth(true, -28, false), 0);
        assert_eq!(tuck_depth(false, -28, true), 0);
    }

    #[test]
    fn only_drops_near_or_below_the_bottom_snap() {
        assert!(near_bottom(1040.0, WORK, 16.0));
        assert!(near_bottom(1024.0, WORK, 16.0));
        assert!(near_bottom(1080.0, WORK, 16.0));
        assert!(!near_bottom(1023.0, WORK, 16.0));
        assert!(!near_bottom(600.0, WORK, 16.0));
    }

    #[test]
    fn stored_bottom_position_round_trips() {
        let position: IslandPosition = serde_json::from_str(r#"{"x":550,"y":580,"edge":"bottom"}"#).unwrap();
        assert!(is_bottom(position));
        assert_eq!(serde_json::to_string(&position).unwrap(), r#"{"x":550,"y":580,"edge":"bottom"}"#);
        assert!(!is_bottom(IslandPosition::at(550, 580)));
    }
}
