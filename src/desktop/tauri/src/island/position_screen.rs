use serde::{Deserialize, Serialize};
use tauri::{Emitter, Monitor, WebviewWindow};

use super::bottom_edge;
use super::geometry::{half_stage, nominal_position, stage_width, COLLAPSED_ISLAND_HEIGHT, STAGE_WINDOW_HEIGHT};
use super::screen;
use super::side::{self, Rect};
use super::state::{mutate_window_state, read_window_state, Edge, IslandPosition, IslandWindowState};

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Serialize)]
pub struct PositionScreen {
    pub(super) id: u32,
    pub(super) left: i32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) top: Option<i32>,
    pub(super) width: i32,
    pub(super) scale: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct AbsentPosition {
    position: IslandPosition,
    stage_width: f64,
}

impl AbsentPosition {
    pub(super) fn is(self, position: IslandPosition) -> bool {
        self.position == position
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Screen {
    pub(super) id: u32,
    pub(super) frame: Rect,
    pub(super) work: Rect,
    pub(super) scale: f64,
}

fn screen_id(name: Option<&String>) -> u32 {
    name.map_or(0, |name| name.bytes().fold(0x811c_9dc5, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)))
}

impl Screen {
    fn of(monitor: &Monitor) -> Self {
        Self {
            id: screen_id(monitor.name()),
            frame: side::full_rect(monitor),
            work: screen::monitor_work_rect(monitor),
            scale: screen::monitor_scale(monitor),
        }
    }

    pub(super) fn mark(self) -> PositionScreen {
        PositionScreen { id: self.id, left: self.frame.0, top: Some(self.frame.1), width: self.frame.2, scale: self.scale }
    }

    fn same_place(self, mark: PositionScreen) -> bool {
        (self.frame.0, self.frame.2) == (mark.left, mark.width) && mark.top.is_none_or(|top| top == self.frame.1)
    }

    fn keeps_a_side(self, mark: PositionScreen) -> bool {
        let (left, top, width, _) = self.frame;
        let same_right = left < 0 && left + width == mark.left + mark.width;
        (left == mark.left || same_right) && mark.top.is_none_or(|marked| marked == top)
    }

    fn holds(self, position: IslandPosition, stage_width: f64) -> bool {
        let (left, top, width, height) = self.frame;
        let (x, y) = position.center(stage_width, self.scale);
        x >= f64::from(left) && x < f64::from(left + width) && y >= f64::from(top) && y < f64::from(top + height)
    }
}

pub(super) fn mark_of(monitor: &Monitor) -> PositionScreen {
    Screen::of(monitor).mark()
}

fn id_is_unique(id: u32, screens: &[Screen]) -> bool {
    id != 0 && screens.iter().filter(|screen| screen.id == id).count() == 1
}

fn mark_among(screen: Screen, screens: &[Screen]) -> PositionScreen {
    PositionScreen { id: if id_is_unique(screen.id, screens) { screen.id } else { 0 }, ..screen.mark() }
}

fn is_changed_twin(screen: Screen, mark: PositionScreen, screens: &[Screen]) -> bool {
    let twins = || screens.iter().filter(|other| screen.id != 0 && other.id == screen.id);
    twins().count() > 1 && screen.keeps_a_side(mark) && twins().filter(|twin| twin.keeps_a_side(mark)).count() == 1
}

fn can_adopt_screen(previous: Option<PositionScreen>, screen: Screen, screens: &[Screen]) -> bool {
    match previous {
        None => true,
        Some(mark) if mark.id == 0 => screen.same_place(mark) || is_changed_twin(screen, mark, screens),
        Some(mark) => mark.id == screen.id,
    }
}

fn is_docked(position: IslandPosition) -> bool {
    matches!(position.edge, Some(Edge::Left | Edge::Right | Edge::Bottom))
}

fn marked(mark: PositionScreen, screens: &[Screen]) -> Option<usize> {
    let only = |fits: &dyn Fn(Screen) -> bool| {
        let mut same = (0..screens.len()).filter(|index| fits(screens[*index]));
        same.next().filter(|_| same.next().is_none())
    };
    if mark.id == 0 {
        return only(&|screen| screen.same_place(mark)).or_else(|| only(&|screen| is_changed_twin(screen, mark, screens)));
    }
    only(&|screen| screen.id == mark.id)
        .or_else(|| only(&|screen| screen.id == mark.id && screen.same_place(mark)))
        .or_else(|| only(&|screen| screen.id == mark.id && is_changed_twin(screen, mark, screens)))
}

pub(super) fn screen_for(position: IslandPosition, screens: &[Screen], stage_width: f64) -> Option<usize> {
    position
        .screen
        .filter(|_| is_docked(position))
        .and_then(|mark| marked(mark, screens))
        .or_else(|| holding_by_mark(position, screens, stage_width, position.screen))
}

fn holding(position: IslandPosition, screens: &[Screen], stage_width: f64, likely: impl Fn(&Screen) -> bool) -> Option<usize> {
    let holds = |index: &usize| screens[*index].holds(position, stage_width);
    (0..screens.len()).filter(holds).find(|index| likely(&screens[*index])).or_else(|| (0..screens.len()).find(holds))
}

fn holding_by_mark(position: IslandPosition, screens: &[Screen], stage_width: f64, mark: Option<PositionScreen>) -> Option<usize> {
    let holds = |index: &usize| screens[*index].holds(position, stage_width);
    let pick = |likely: &dyn Fn(&Screen) -> bool| (0..screens.len()).filter(holds).find(|index| likely(&screens[*index]));
    mark.and_then(|mark| {
        pick(&|screen| screen.same_place(mark) && (screen.scale - mark.scale).abs() < f64::EPSILON)
            .or_else(|| pick(&|screen| screen.same_place(mark)))
            .or_else(|| id_is_unique(mark.id, screens).then(|| pick(&|screen| screen.id == mark.id)).flatten())
    })
    .or_else(|| (0..screens.len()).find(holds))
}

pub(super) fn monitor_under(window: &WebviewWindow, position: IslandPosition) -> Option<Monitor> {
    let mut monitors = window.available_monitors().ok()?;
    let index = dropped_on(position, &screens(&monitors), stage_width(), screen::window_scale(window).ok())?;
    Some(monitors.swap_remove(index))
}

fn dropped_on(position: IslandPosition, screens: &[Screen], stage_width: f64, window_scale: Option<f64>) -> Option<usize> {
    holding(position, screens, stage_width, |screen| window_scale == Some(screen.scale))
}

fn dropped_mark(position: IslandPosition, screens: &[Screen], stage_width: f64, window_scale: Option<f64>) -> Option<PositionScreen> {
    dropped_on(position, screens, stage_width, window_scale).map(|index| mark_among(screens[index], screens))
}

pub(super) fn on_its_screen(window: &WebviewWindow, position: IslandPosition) -> IslandPosition {
    let screen = window
        .available_monitors()
        .ok()
        .and_then(|monitors| dropped_mark(position, &screens(&monitors), stage_width(), screen::window_scale(window).ok()));
    IslandPosition { screen, ..position }
}

fn docked_on(position: IslandPosition, screen: Screen, screens: &[Screen], stage_width: f64) -> IslandPosition {
    let stage_px = (stage_width * screen.scale).round() as i32;
    let here = screen.mark();
    let adopt = can_adopt_screen(position.screen, screen, screens);
    let track_here = adopt || position.screen.is_some_and(|mark| mark.id != 0);
    let (x, y) = match side::stored_side(position) {
        Some((edge, along)) => side::stage_position(edge, along, screen.work, stage_px, COLLAPSED_ISLAND_HEIGHT * screen.scale),
        None => {
            let moved = position
                .screen
                .filter(|_| track_here)
                .filter(|mark| (mark.left, mark.width, mark.scale) != (here.left, here.width, here.scale));
            let x = moved.map_or(position.x, |mark| {
                let center = f64::from(position.x) + stage_width * mark.scale / 2.0;
                let along = ((center - f64::from(mark.left)) / f64::from(mark.width.max(1))).clamp(0.0, 1.0);
                (f64::from(here.left) + along * f64::from(here.width) - stage_width * here.scale / 2.0).round() as i32
            });
            (x, bottom_edge::stage_y(screen.work, (STAGE_WINDOW_HEIGHT * screen.scale).round() as i32, 0))
        }
    };
    let next_mark = if adopt {
        Some(mark_among(screen, screens))
    } else {
        position.screen.map(|mark| if mark.id != 0 { PositionScreen { id: mark.id, ..here } } else { mark })
    };
    IslandPosition { x, y, screen: next_mark, ..position }
}

pub(super) fn settled(state: IslandWindowState, screens: &[Screen], stage_width: f64) -> IslandWindowState {
    if screens.is_empty() {
        return state;
    }
    let Some(saved) = state.custom_position else {
        return IslandWindowState { absent_position: None, ..state };
    };
    let saved_width = state.absent_position.filter(|absent| absent.is(saved)).map_or(stage_width, |absent| absent.stage_width);
    let Some(index) = screen_for(saved, screens, saved_width) else {
        return IslandWindowState {
            absent_position: Some(AbsentPosition { position: saved, stage_width: saved_width }),
            attached_edge: state.attached_edge.filter(|edge| *edge == Edge::Top),
            ..state
        };
    };
    let screen = screens[index];
    let mut position = if is_docked(saved) {
        docked_on(saved, screen, screens, saved_width)
    } else {
        let next_mark = if can_adopt_screen(saved.screen, screen, screens) { Some(mark_among(screen, screens)) } else { saved.screen };
        IslandPosition { screen: next_mark, ..saved }
    };
    if side::stored_side(position).is_none() {
        position.x += half_stage(saved_width, screen.scale) - half_stage(stage_width, screen.scale);
    }
    IslandWindowState {
        custom_position: Some(position),
        absent_position: None,
        attached_edge: if is_docked(position) { position.edge } else { state.attached_edge.filter(|edge| *edge == Edge::Top) },
        ..state
    }
}

pub(super) fn screens(monitors: &[Monitor]) -> Vec<Screen> {
    monitors.iter().map(Screen::of).collect()
}

pub(super) fn settle(window: &WebviewWindow, state: IslandWindowState) -> IslandWindowState {
    if state.is_dragging || state.custom_position.is_none() {
        return state;
    }
    let monitors = window.available_monitors().unwrap_or_default();
    let next = settled(state, &screens(&monitors), stage_width());
    let mut kept = false;
    mutate_window_state(|current| {
        if current.custom_position == state.custom_position && !current.is_dragging {
            current.custom_position = next.custom_position;
            current.absent_position = next.absent_position;
            kept = true;
        }
        *current
    });
    if let Some(position) = to_save_again(state, next).filter(|_| kept) {
        let _ = window.emit(super::ISLAND_POSITION_CHANGED_EVENT, nominal_position(window, position));
    }
    next
}

pub(super) fn to_save_again(before: IslandWindowState, after: IslandWindowState) -> Option<IslandPosition> {
    let id = |position: IslandPosition| position.screen.map(|mark| mark.id);
    after.placed_position().filter(|position| before.custom_position.and_then(id) != id(*position))
}

pub(super) fn placed_monitor(window: &WebviewWindow, state: IslandWindowState) -> Option<Monitor> {
    let position = state.placed_position()?;
    let mut monitors = window.available_monitors().ok()?;
    let index = screen_for(position, &screens(&monitors), stage_width())?;
    Some(monitors.swap_remove(index))
}

pub(super) fn width_shift(window: &WebviewWindow, previous: f64, next: f64) -> i32 {
    let monitors = window.available_monitors().unwrap_or_default();
    shift_between(read_window_state(), &screens(&monitors), previous, next).unwrap_or_else(|| {
        let scale = screen::window_scale(window).unwrap_or(1.0);
        half_stage(previous, scale) - half_stage(next, scale)
    })
}

pub(super) fn shift_between(state: IslandWindowState, screens: &[Screen], previous: f64, next: f64) -> Option<i32> {
    let position = state.placed_position().filter(|_| !state.is_dragging)?;
    let scale = screens[screen_for(position, screens, previous)?].scale;
    Some(half_stage(previous, scale) - half_stage(next, scale))
}

#[cfg(test)]
#[path = "position_screen_tests.rs"]
mod tests;
