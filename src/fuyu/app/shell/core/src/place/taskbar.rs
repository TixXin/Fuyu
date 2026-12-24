use super::hit::{cursor_on_island, island_area};
use super::state::Stage;
use super::types::{Area, Edge, Mode, Position, Rect};

const PANEL_GAP: f64 = 8.0;
const PANEL_ROOM: f64 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockStatus {
    Shown,
    BarHidden,
    Fullscreen,
    NoRoom,
    NoTaskbar,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dock {
    pub status: DockStatus,
    pub slot: Option<Rect>,
    pub edge: Option<Edge>,
    pub bar: Option<Rect>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PanelSpace {
    pub lift: i32,
    pub room_left: i32,
    pub room_right: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Taskbar {
    pub supported: bool,
    pub dock: Option<Dock>,
    pub held: Option<(i32, i32)>,
    pub panel: Option<PanelSpace>,
}

impl Default for Taskbar {
    fn default() -> Self {
        Self {
            supported: true,
            dock: None,
            held: None,
            panel: None,
        }
    }
}

pub(crate) fn keep_flag(previous: Option<Position>, next: Position) -> Position {
    match previous.filter(|position| position.taskbar) {
        Some(position) => Position {
            taskbar: true,
            along: position.along,
            ..next
        },
        None => next,
    }
}

pub fn size_on_bar(stage: &Stage, scale: f64) -> (i32, i32) {
    let factor = stage.collapsed_scale * scale;
    (
        (stage.collapsed_width * factor).round() as i32,
        (stage.collapsed_height * factor).round() as i32,
    )
}

pub(crate) fn panel_room(stage: &Stage) -> f64 {
    if stage.wants_taskbar() {
        PANEL_ROOM
    } else {
        0.0
    }
}

fn slot_on_bar(dock: Dock) -> Option<Rect> {
    let stays = matches!(dock.status, DockStatus::Shown | DockStatus::Fullscreen);
    dock.slot
        .filter(|_| stays && dock.edge == Some(Edge::Bottom))
}

pub(crate) fn panel_space(dock: Dock, island_height: i32, scale: f64) -> Option<PanelSpace> {
    let slot = slot_on_bar(dock)?;
    let bar = dock.bar.unwrap_or(slot);
    let gap = (PANEL_GAP * scale).round() as i32;
    let island_bottom = (slot.top + slot.bottom() + island_height) / 2;
    let center = (slot.left + slot.right()) / 2;
    Some(PanelSpace {
        lift: island_bottom - slot.top + gap,
        room_left: (center - bar.left - gap).max(0),
        room_right: (bar.right() - center - gap).max(0),
    })
}

pub(crate) fn panel_shift(width: f64, room_left: f64, room_right: f64) -> f64 {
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

fn panel_window(window: Area, stage: &Stage) -> Option<(Area, f64)> {
    let space = stage
        .taskbar
        .panel
        .filter(|_| stage.wants_taskbar() && stage.is_expanded())?;
    let lift = f64::from(space.lift);
    let panel_width = island_area(window, stage).width;
    let shift = panel_shift(
        panel_width,
        f64::from(space.room_left),
        f64::from(space.room_right),
    );
    Some((
        Area {
            left: window.left + shift,
            height: window.height - lift,
            ..window
        },
        lift,
    ))
}

pub(crate) fn panel_area(window: Area, stage: &Stage) -> Option<Area> {
    panel_window(window, stage).map(|(panel, _)| island_area(panel, stage))
}

pub(crate) fn cursor_on_bar_or_panel(
    window: Area,
    cursor: (f64, f64),
    stage: &Stage,
) -> Option<bool> {
    let (panel, lift) = panel_window(window, stage)?;
    let bar = Stage {
        mode: Mode::Collapsed,
        ..*stage
    };
    let island = island_area(window, &bar);
    let gap_top = window.bottom() - lift;
    let between = cursor.0 >= island.left
        && cursor.0 <= island.right()
        && cursor.1 >= gap_top
        && cursor.1 <= island.top;
    Some(
        between || cursor_on_island(window, cursor, &bar) || cursor_on_island(panel, cursor, stage),
    )
}

pub(crate) fn stage_on_bar(
    dock: Dock,
    island: (i32, i32),
    stage: (i32, i32),
) -> Option<(i32, i32)> {
    let slot = slot_on_bar(dock)?;
    let x = slot.right() - (slot.width + stage.0) / 2;
    let y = (slot.top + slot.bottom() + island.1) / 2 - stage.1;
    Some((x, y))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OnBar {
    pub(crate) origin: Option<(i32, i32)>,
    pub(crate) panel: Option<PanelSpace>,
}

pub(crate) fn on_bar(stage: &Stage, scale: f64, stage_size: (i32, i32)) -> OnBar {
    if !stage.wants_taskbar() {
        return OnBar::default();
    }
    let island = size_on_bar(stage, scale);
    if let Some(held) = stage.taskbar.held {
        return OnBar {
            origin: Some(held),
            panel: None,
        };
    }
    let Some(dock) = stage.taskbar.dock else {
        return OnBar::default();
    };
    let origin = stage_on_bar(dock, island, stage_size);
    OnBar {
        origin,
        panel: origin.and_then(|_| panel_space(dock, island.1, scale)),
    }
}

pub fn is_raised(on_taskbar: bool, mode: Mode) -> bool {
    on_taskbar && mode == Mode::Expanded
}
