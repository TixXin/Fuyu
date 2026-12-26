use std::sync::{Arc, Mutex, PoisonError};

use serde::Serialize;
use tauri::{AppHandle, Emitter, Manager, Monitor, WebviewWindow};

use super::geometry::apply_stage_geometry;
use super::screen;
use super::state::{read_window_state, Edge, IslandMode, IslandPosition, IslandWindowState};
use crate::taskbar_host::{self, BarEdge, DockState, DockStatus, Rect};

pub(crate) const TASKBAR_CHANGED_EVENT: &str = "island-taskbar-changed";
const ISLAND_ORDER: u8 = 0;
const PANEL_GAP: f64 = 8.0;
const PANEL_ROOM: f64 = 96.0;
pub(super) const ICON_WIDTH: f64 = 44.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OffTaskbar {
    NoRoom,
    Hidden,
    NoTaskbar,
    Unreadable,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandTaskbar {
    pub(super) docked: bool,
    pub(super) placed: bool,
    pub(super) reason: Option<OffTaskbar>,
    light: bool,
    lift: u32,
    room_left: u32,
    room_right: u32,
    room: u32,
    icon_only: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PanelSpace {
    lift: i32,
    room_left: i32,
    room_right: i32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Reservation {
    monitor: (i32, i32, u32, u32),
    widths: (i32, i32),
}

static RESERVED: Mutex<Option<Reservation>> = Mutex::new(None);
static REPORTED: Mutex<IslandTaskbar> =
    Mutex::new(IslandTaskbar { docked: false, placed: false, reason: None, light: false, lift: 0, room_left: 0, room_right: 0, room: 0, icon_only: false });
static PANEL: Mutex<Option<PanelSpace>> = Mutex::new(None);

fn set_panel(next: Option<PanelSpace>) {
    *PANEL.lock().unwrap_or_else(PoisonError::into_inner) = next;
}

fn panel() -> Option<PanelSpace> {
    *PANEL.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn supported() -> bool {
    taskbar_host::supported()
}

pub(super) fn wanted(state: IslandWindowState) -> bool {
    state.placed_position().is_some_and(|position| position.taskbar && position.edge == Some(Edge::Bottom))
}

pub(super) fn keep_flag(previous: Option<IslandPosition>, next: IslandPosition) -> IslandPosition {
    match previous.filter(|position| position.taskbar) {
        Some(position) => IslandPosition { taskbar: true, along: position.along, ..next },
        None => next,
    }
}

pub(super) fn collapsed_size(state: IslandWindowState, scale: f64) -> (i32, i32) {
    let factor = state.collapsed_scale * scale;
    ((state.collapsed_width * factor).round() as i32, (state.collapsed_height * factor).round() as i32)
}

pub(super) fn bar_widths(state: IslandWindowState, scale: f64) -> (i32, i32) {
    (collapsed_size(state, scale).0, (ICON_WIDTH * state.collapsed_scale * scale).round() as i32)
}

fn monitor_key(monitor: &Monitor) -> (i32, i32, u32, u32) {
    let (origin, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
    (origin.x, origin.y, size.width, size.height)
}

fn reapply(app: &AppHandle) {
    let Ok(window) = super::main_window(app) else {
        return;
    };
    if let Err(error) = apply_stage_geometry(&window, read_window_state(), false) {
        eprintln!("Failed to follow the taskbar: {error}");
    }
}

fn sync(window: &WebviewWindow, monitor: &Monitor, widths: (i32, i32)) {
    let next = Reservation { monitor: monitor_key(monitor), widths };
    let Some(hwnd) = taskbar_host::handle(window) else {
        return;
    };
    let mut reserved = RESERVED.lock().unwrap_or_else(PoisonError::into_inner);
    match *reserved {
        Some(current) if current == next => {}
        Some(current) if current.monitor == next.monitor => taskbar_host::resize_reserved(window, widths),
        _ => {
            let app = window.app_handle().clone();
            let (x, y, w, h) = next.monitor;
            let monitor = Rect::new(x, y, x + w as i32, y + h as i32);
            taskbar_host::reserve(window.clone(), hwnd, Some(monitor), widths, ISLAND_ORDER, Arc::new(move || reapply(&app)));
        }
    }
    *reserved = Some(next);
}

fn release(window: &WebviewWindow) {
    if RESERVED.lock().unwrap_or_else(PoisonError::into_inner).take().is_some() {
        taskbar_host::undock(window);
    }
}

fn report(window: &WebviewWindow, next: IslandTaskbar) {
    let mut reported = REPORTED.lock().unwrap_or_else(PoisonError::into_inner);
    if *reported != next {
        *reported = next;
        let _ = window.emit(TASKBAR_CHANGED_EVENT, next);
    }
}

pub(super) fn lift(window: &WebviewWindow) {
    release(window);
    set_panel(None);
    report(window, IslandTaskbar::default());
}

pub(super) fn panel_room(state: IslandWindowState) -> f64 {
    if wanted(state) && supported() {
        PANEL_ROOM
    } else {
        0.0
    }
}

fn slot_on_bar(state: DockState) -> Option<Rect> {
    let stays = matches!(state.status, DockStatus::Shown | DockStatus::Fullscreen);
    state.rect.filter(|_| stays && state.edge == Some(BarEdge::Bottom))
}

fn off_taskbar(state: DockState) -> OffTaskbar {
    match state.status {
        DockStatus::BarHidden => OffTaskbar::Hidden,
        DockStatus::NoTaskbar => OffTaskbar::NoTaskbar,
        _ if state.edge != Some(BarEdge::Bottom) => OffTaskbar::NoTaskbar,
        DockStatus::Unreadable => OffTaskbar::Unreadable,
        DockStatus::NoRoom | DockStatus::Shown | DockStatus::Fullscreen => OffTaskbar::NoRoom,
    }
}

fn panel_space(state: DockState, island_height: i32, scale: f64) -> Option<PanelSpace> {
    let rect = slot_on_bar(state)?;
    let bar = state.bar.unwrap_or(rect);
    let gap = (PANEL_GAP * scale).round() as i32;
    let island_bottom = (rect.top + rect.bottom + island_height) / 2;
    let center = (rect.left + rect.right) / 2;
    Some(PanelSpace {
        lift: island_bottom - rect.top + gap,
        room_left: (center - bar.left - gap).max(0),
        room_right: (bar.right - center - gap).max(0),
    })
}

fn panel_shift(width: f64, room_left: f64, room_right: f64) -> f64 {
    let half = width / 2.0;
    if width >= room_left + room_right {
        (room_right - room_left) / 2.0
    } else if half > room_left {
        half - room_left
    } else if half > room_right {
        room_right - half
    } else {
        0.0
    }
}

fn panel_window(
    (left, top, width, height): (f64, f64, f64, f64),
    state: IslandWindowState,
) -> Option<(f64, f64, f64, f64, f64)> {
    let space = panel().filter(|_| wanted(state) && matches!(state.mode, IslandMode::Expanded))?;
    let lift = f64::from(space.lift);
    let panel_width = super::geometry::island_rect(left, top, width, height, state).width;
    let shift = panel_shift(panel_width, f64::from(space.room_left), f64::from(space.room_right));
    Some((left + shift, top, width, height - lift, lift))
}

pub(super) fn panel_on_screen(window: (f64, f64, f64, f64), state: IslandWindowState) -> Option<super::geometry::IslandOnScreen> {
    let (left, top, width, height, _) = panel_window(window, state)?;
    Some(super::geometry::island_rect(left, top, width, height, state))
}

pub(super) fn cursor_on_bar_or_panel(
    (left, top, width, height): (f64, f64, f64, f64),
    (x, y): (f64, f64),
    state: IslandWindowState,
) -> Option<bool> {
    let (panel_left, panel_top, panel_width, panel_height, lift) = panel_window((left, top, width, height), state)?;
    let bar = IslandWindowState { mode: IslandMode::Collapsed, ..state };
    let on_bar = super::geometry::cursor_on_island(left, top, width, height, x, y, bar);
    let on_panel = super::geometry::cursor_on_island(panel_left, panel_top, panel_width, panel_height, x, y, state);
    let between = {
        let rect = super::geometry::island_rect(left, top, width, height, bar);
        x >= rect.left && x <= rect.left + rect.width && y >= top + height - lift && y <= rect.top
    };
    Some(on_bar || on_panel || between)
}

pub(super) use super::taskbar_drag::TaskbarDrop;

pub(crate) fn reported() -> IslandTaskbar {
    *REPORTED.lock().unwrap_or_else(PoisonError::into_inner)
}

fn stage_on_bar(state: DockState, island: (i32, i32), stage: (i32, i32)) -> Option<(i32, i32)> {
    let rect = slot_on_bar(state)?;
    let x = rect.right - (rect.right - rect.left + stage.0) / 2;
    let y = (rect.top + rect.bottom + island.1) / 2 - stage.1;
    Some((x, y))
}

pub(super) fn stage_position(
    window: &WebviewWindow,
    monitor: &Monitor,
    state: IslandWindowState,
    stage: (i32, i32),
) -> Option<(i32, i32)> {
    if !wanted(state) || !supported() {
        release(window);
        set_panel(None);
        report(window, IslandTaskbar::default());
        return None;
    }
    let scale = screen::monitor_scale(monitor);
    let island = collapsed_size(state, scale);
    let widths = bar_widths(state, scale);
    sync(window, monitor, widths);
    let held = super::taskbar_drag::held_position();
    if held.is_none() {
        taskbar_host::set_preferred(window, state.placed_position().and_then(|position| position.along));
    }
    let dock = taskbar_host::current(window);
    let placed = held.or_else(|| dock.and_then(|dock| stage_on_bar(dock, island, stage)));
    let space = dock.filter(|_| held.is_none() && placed.is_some()).and_then(|dock| panel_space(dock, island.1, scale));
    set_panel(space);
    taskbar_host::set_raised(window, raised(placed.is_some(), state.mode));
    let css = |value: i32| (f64::from(value) / scale.max(0.1)).round().max(0.0) as u32;
    report(window, IslandTaskbar {
        docked: true,
        placed: placed.is_some(),
        reason: dock.filter(|_| placed.is_none()).map(off_taskbar),
        light: dock.is_some_and(|dock| dock.light),
        lift: space.map_or(0, |space| css(space.lift)),
        room_left: space.map_or(0, |space| css(space.room_left)),
        room_right: space.map_or(0, |space| css(space.room_right)),
        room: dock.filter(|_| placed.is_some()).map_or(0, |dock| room_css(dock.room, scale)),
        icon_only: placed.is_some() && widths.0 <= widths.1,
    });
    placed
}

pub(super) fn mode_changed(window: &WebviewWindow, state: IslandWindowState) {
    taskbar_host::set_raised(window, raised(wanted(state) && reported().placed, state.mode));
}

fn room_css(room: i32, scale: f64) -> u32 {
    (f64::from(room) / scale.max(0.1)).floor().max(0.0) as u32
}

fn raised(placed: bool, mode: IslandMode) -> bool {
    placed && matches!(mode, IslandMode::Expanded)
}

#[tauri::command]
pub fn start_island_taskbar_drag(app: AppHandle) -> Result<(), String> {
    super::taskbar_drag::start(&super::main_window(&app)?)
}

#[tauri::command]
pub fn end_island_taskbar_drag() {
    super::taskbar_drag::stop();
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shown(left: i32, right: i32) -> DockState {
        DockState { status: DockStatus::Shown, rect: Some(Rect::new(left, 2100, right, 2160)), edge: Some(BarEdge::Bottom), light: false, bar: None, room: 0 }
    }

    #[test]
    fn the_collapsed_island_ends_at_the_slot_and_sits_in_the_middle_of_the_bar() {
        let (x, y) = stage_on_bar(shown(2800, 3200), (400, 44), (1200, 900)).unwrap();
        assert_eq!(x + (1200 - 400) / 2 + 400, 3200);
        assert_eq!(y + 900 - 44 / 2, 2130);
    }

    #[test]
    fn a_slot_not_yet_resized_keeps_the_island_where_it_is() {
        let before = stage_on_bar(shown(2800, 3200), (400, 44), (1200, 900)).unwrap();
        assert_eq!(stage_on_bar(shown(2800, 3200), (520, 44), (1200, 900)).unwrap(), before);
        let (x, _) = stage_on_bar(shown(2680, 3200), (520, 44), (1200, 900)).unwrap();
        assert_eq!(x + (1200 - 520) / 2 + 520, 3200);
    }

    #[test]
    fn only_an_open_island_on_the_bar_stays_raised() {
        assert!(raised(true, IslandMode::Expanded));
        assert!(!raised(true, IslandMode::Collapsed));
        assert!(!raised(false, IslandMode::Expanded));
    }

    #[test]
    fn the_panel_rises_from_the_top_of_the_bar_with_a_gap() {
        let bar = DockState { bar: Some(Rect::new(0, 2100, 3840, 2160)), ..shown(2800, 3200) };
        let space = panel_space(bar, 44, 1.5).unwrap();
        assert_eq!(space.lift, (2100 + 2160 + 44) / 2 - 2100 + 12);
        assert_eq!((space.room_left, space.room_right), (3000 - 12, 3840 - 3000 - 12));
        assert_eq!(panel_space(DockState { status: DockStatus::Fullscreen, ..bar }, 44, 1.5), Some(space));
        assert!(panel_space(DockState { status: DockStatus::BarHidden, ..bar }, 44, 1.0).is_none());
    }

    #[test]
    fn the_panel_moves_inward_near_the_edges_of_the_taskbar() {
        assert_eq!(panel_shift(600.0, 1000.0, 1000.0), 0.0);
        assert_eq!(panel_shift(600.0, 1000.0, 200.0), -100.0);
        assert_eq!(panel_shift(600.0, 100.0, 1000.0), 200.0);
        assert_eq!(panel_shift(600.0, 100.0, 300.0), 100.0);
    }

    #[test]
    fn a_press_on_the_panel_above_the_bar_is_not_outside_the_island() {
        use super::super::outside_click::pressed_outside;
        use windows::Win32::Foundation::{POINT, RECT};

        let stage = RECT { left: 100, top: 580, right: 920, bottom: 1040 };
        let position = IslandPosition { edge: Some(Edge::Bottom), taskbar: true, ..IslandPosition::at(100, 580) };
        let card = IslandWindowState {
            mode: IslandMode::Expanded,
            attached_edge: Some(Edge::Bottom),
            custom_position: Some(position),
            expanded_width: 400.0,
            expanded_height: 110.0,
            expanded_scale: 1.0,
            stage_logical_width: 820.0,
            ..IslandWindowState::default()
        };
        set_panel(Some(PanelSpace { lift: 49, room_left: 101, room_right: 1700 }));
        let outside = |x: i32, y: i32| pressed_outside(false, true, POINT { x, y }, stage, card);
        let seen = [(609, 890), (790, 920), (430, 920), (320, 950), (609, 870)].map(|(x, y)| outside(x, y));
        set_panel(None);
        assert_eq!(seen, [false, false, false, true, true]);
    }

    #[test]
    fn a_full_screen_app_leaves_the_island_in_its_slot_instead_of_above_the_bar() {
        let shown_at = stage_on_bar(shown(2800, 3200), (400, 44), (1200, 900));
        let fullscreen = DockState { status: DockStatus::Fullscreen, ..shown(2800, 3200) };
        assert_eq!(stage_on_bar(fullscreen, (400, 44), (1200, 900)), shown_at);
    }

    #[test]
    fn falls_back_when_the_bar_is_hidden_full_or_on_a_side() {
        let island = (400, 44);
        let stage = (1200, 900);
        assert!(stage_on_bar(DockState { status: DockStatus::BarHidden, ..shown(0, 400) }, island, stage).is_none());
        assert!(stage_on_bar(DockState { status: DockStatus::NoRoom, rect: None, edge: Some(BarEdge::Bottom), light: false, bar: None, room: 0 }, island, stage).is_none());
        assert!(stage_on_bar(DockState { edge: Some(BarEdge::Left), ..shown(0, 400) }, island, stage).is_none());
    }

    #[test]
    fn the_room_is_rounded_down_and_the_smallest_bar_is_one_icon() {
        assert_eq!(room_css(151, 1.5), 100);
        assert_eq!(room_css(0, 1.25), 0);
        let state = IslandWindowState { collapsed_width: 280.0, collapsed_scale: 1.25, ..IslandWindowState::default() };
        assert_eq!(bar_widths(state, 2.0), (700, 110));
    }

    #[test]
    fn says_why_the_island_is_not_on_the_taskbar() {
        let off = |status, edge| off_taskbar(DockState { status, rect: None, edge, light: false, bar: None, room: 0 });
        let bottom = Some(BarEdge::Bottom);
        assert_eq!(off(DockStatus::NoRoom, bottom), OffTaskbar::NoRoom);
        assert_eq!(off(DockStatus::Fullscreen, bottom), OffTaskbar::NoRoom);
        assert_eq!(off(DockStatus::BarHidden, bottom), OffTaskbar::Hidden);
        assert_eq!(off(DockStatus::Unreadable, bottom), OffTaskbar::Unreadable);
        assert_eq!(off(DockStatus::NoTaskbar, None), OffTaskbar::NoTaskbar);
        assert_eq!(off(DockStatus::Shown, Some(BarEdge::Left)), OffTaskbar::NoTaskbar);
        let sent = serde_json::to_value(IslandTaskbar { docked: true, reason: Some(OffTaskbar::NoRoom), ..IslandTaskbar::default() }).unwrap();
        assert_eq!(sent["reason"], "noRoom");
    }

    #[test]
    fn a_taskbar_position_keeps_its_flag_when_the_island_changes_monitor() {
        let previous = IslandPosition { taskbar: true, ..IslandPosition::at(10, 20) };
        assert!(keep_flag(Some(previous), IslandPosition::at(500, 600)).taskbar);
        let dragged = IslandPosition { taskbar: true, along: Some(0.3), ..IslandPosition::at(10, 20) };
        assert_eq!(keep_flag(Some(dragged), IslandPosition::at(500, 600)).along, Some(0.3));
        assert!(!keep_flag(None, IslandPosition::at(500, 600)).taskbar);
        let stored: IslandPosition = serde_json::from_str(r#"{"x":1,"y":2,"edge":"bottom","taskbar":true}"#).unwrap();
        assert!(stored.taskbar);
        assert_eq!(serde_json::to_string(&IslandPosition::at(1, 2)).unwrap(), r#"{"x":1,"y":2}"#);
    }
}
