use super::notch::Notch;
use super::screens::Screen;
use super::side::{is_outer_edge, side_position};
use super::size::{COLLAPSED_HEIGHT, STAGE_HEIGHT};
use super::state::Stage;
use super::types::{Edge, Position, Rect, TuckStyle};

pub const HOME_DISTANCE: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TopEdge {
    pub y: i32,
    pub reach: i32,
}

impl TopEdge {
    pub fn new(screen_top: i32, work_top: i32, under_menu_bar: bool) -> Self {
        let reach = screen_top + top_inset(screen_top, work_top);
        Self {
            y: if under_menu_bar { reach } else { screen_top },
            reach,
        }
    }

    pub(crate) fn near(self, y: f64, snap: f64) -> bool {
        y <= f64::from(self.reach) + snap
    }

    pub(crate) fn snapped(self, y: i32, snap: f64) -> i32 {
        if self.near(f64::from(y), snap) {
            self.y
        } else {
            y
        }
    }
}

pub(crate) fn top_inset(screen_top: i32, work_top: i32) -> i32 {
    (work_top - screen_top).max(0)
}

pub(crate) fn has_top_inset(screen: &Screen) -> bool {
    top_inset(screen.frame.top, screen.work.top) > 0
}

pub fn any_top_inset(screens: &[Screen]) -> bool {
    screens.iter().any(has_top_inset)
}

pub(crate) fn screen_below(
    (x, y): (f64, f64),
    frames: impl IntoIterator<Item = Rect>,
) -> Option<usize> {
    frames
        .into_iter()
        .enumerate()
        .filter(|(_, frame)| {
            x >= f64::from(frame.left) && x < f64::from(frame.right()) && y < f64::from(frame.top)
        })
        .min_by_key(|(_, frame)| frame.top)
        .map(|(index, _)| index)
}

pub(crate) fn tucked_top_offset(
    collapsed_scale: f64,
    scale: f64,
    tuck_style: TuckStyle,
    lip: Option<f64>,
) -> i32 {
    let height = COLLAPSED_HEIGHT * collapsed_scale;
    match tuck_style.visible_height(lip) {
        Some(visible) => -((height - visible).max(0.0) * scale).round() as i32,
        None => -(height * scale).ceil() as i32,
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct TopTuck {
    pub(crate) edge_y: i32,
    pub(crate) normal_y: i32,
    pub(crate) offset: i32,
    pub(crate) notch: Option<Notch>,
    pub(crate) scale: f64,
    pub(crate) is_outer: bool,
}

impl TopTuck {
    pub(crate) fn y(self) -> i32 {
        let raw = match self.notch {
            Some(notch) if notch.slides_to_tuck() => {
                self.edge_y - (notch.tucked_depth() * self.scale).round() as i32
            }
            Some(_) => self.normal_y,
            None => self.edge_y + self.offset,
        };
        if self.is_outer {
            raw
        } else {
            raw.max(self.edge_y)
        }
    }
}

pub(crate) fn is_top_attached(position: Option<Position>, margin_y: f64, top: i32) -> bool {
    match position {
        Some(position) => position.y == top,
        None => margin_y <= 0.0,
    }
}

pub(crate) fn near_home(stage_x: i32, stage_width: f64, frame: Rect, distance: f64) -> bool {
    let island_center = f64::from(stage_x) + stage_width / 2.0;
    let screen_center = f64::from(frame.left) + f64::from(frame.width) / 2.0;
    (island_center - screen_center).abs() <= distance
}

pub(crate) fn bottom_stage_y(work: Rect, stage_height: i32, tuck_depth: i32) -> i32 {
    work.bottom() - stage_height + tuck_depth
}

pub(crate) fn nominal_bottom_y(screen: &Screen) -> i32 {
    bottom_stage_y(screen.work, (STAGE_HEIGHT * screen.scale).round() as i32, 0)
}

pub(crate) fn bottom_tuck_depth(tucked: bool, tucked_top_offset: i32, is_outer: bool) -> i32 {
    if tucked && is_outer {
        -tucked_top_offset
    } else {
        0
    }
}

pub(crate) fn near_bottom(island_bottom: f64, work: Rect, snap: f64) -> bool {
    island_bottom >= f64::from(work.bottom()) - snap
}

pub(crate) fn bottom_position(stage: &Stage, screen: &Screen) -> Position {
    let stage_width = (stage.window_width() * screen.scale).round() as i32;
    let x = screen.frame.left + (screen.frame.width - stage_width) / 2;
    Position {
        edge: Some(Edge::Bottom),
        screen: Some(screen.mark()),
        ..Position::at(x, nominal_bottom_y(screen))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DockTarget {
    Left,
    Right,
    Bottom,
    Taskbar,
}

pub fn dock_position(
    stage: &Stage,
    screens: &[Screen],
    index: usize,
    target: DockTarget,
) -> Option<Position> {
    let screen = screens.get(index)?;
    let on_side = |edge| {
        is_outer_edge(edge, screen, screens).then(|| side_position(stage, screen, edge, 0.5))
    };
    match target {
        DockTarget::Left => on_side(Edge::Left),
        DockTarget::Right => on_side(Edge::Right),
        DockTarget::Bottom => Some(bottom_position(stage, screen)),
        DockTarget::Taskbar => stage.taskbar.supported.then(|| Position {
            taskbar: true,
            ..bottom_position(stage, screen)
        }),
    }
}
