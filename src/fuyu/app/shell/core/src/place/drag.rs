use super::edges::{
    HOME_DISTANCE, TopEdge, bottom_position, near_bottom, near_home, nominal_bottom_y, screen_below,
};
use super::fit::{StageAlign, shell_left, shell_top};
use super::hit::island_area;
use super::notch::under_menu_bar;
use super::screens::{Screen, dropped_mark, dropped_on, home_screen, position_to_save, screen_at};
use super::side::{
    EDGE_SNAP_DISTANCE, along_for, is_outer, is_outer_edge, near_side, side_position,
};
use super::size::COLLAPSED_HEIGHT;
use super::state::Stage;
use super::types::{Area, Edge, Position, Rect};

pub const CENTER_SNAP_DISTANCE: f64 = 12.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct DropScreen {
    pub(crate) frame: Rect,
    pub(crate) work: Rect,
    pub(crate) scale: f64,
    pub(crate) top: TopEdge,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CenterSnap {
    pub edge: Edge,
    pub offset: (i32, i32),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DragHint {
    pub edge: Edge,
    pub offset: f64,
}

fn drop_screens(stage: &Stage, screens: &[Screen]) -> Vec<DropScreen> {
    screens
        .iter()
        .map(|screen| DropScreen {
            frame: screen.frame,
            work: screen.work,
            scale: screen.scale,
            top: screen.top_edge(under_menu_bar(stage, screen)),
        })
        .collect()
}

pub(crate) fn screen_under(island: Area, screens: &[DropScreen]) -> Option<usize> {
    let (x, y) = island.center();
    screens
        .iter()
        .position(|screen| {
            let frame = screen.frame;
            x >= f64::from(frame.left)
                && x < f64::from(frame.right())
                && y >= f64::from(frame.top)
                && y < f64::from(frame.bottom())
        })
        .or_else(|| screen_below((x, y), screens.iter().map(|screen| screen.frame)))
}

pub(crate) fn hint_for(
    island: Area,
    work: Rect,
    top: TopEdge,
    snap: f64,
    collapsed: bool,
    outer: impl Fn(Edge) -> bool,
) -> Option<Edge> {
    let side = collapsed
        .then(|| near_side(island.left, island.width, work, snap))
        .flatten()
        .filter(|edge| outer(*edge));
    side.or_else(|| near_bottom(island.bottom(), work, snap).then_some(Edge::Bottom))
        .or_else(|| top.near(island.top, snap).then_some(Edge::Top))
}

pub(crate) fn hint_offset(
    edge: Edge,
    work: Rect,
    top: TopEdge,
    window: (f64, f64),
    scale: f64,
) -> f64 {
    let (line, origin) = match edge {
        Edge::Left => (work.left, window.0),
        Edge::Right => (work.right(), window.0),
        Edge::Top => (top.y, window.1),
        Edge::Bottom => (work.bottom(), window.1),
    };
    ((f64::from(line) - origin) / scale * 10.0).round() / 10.0
}

fn center_offset(island: Area, work: Rect, edge: Edge, reach: f64) -> Option<(f64, f64)> {
    let (x, y) = island.center();
    let (work_x, work_y) = Area::from(work).center();
    let offset = if edge.is_side() {
        (0.0, work_y - y)
    } else {
        (work_x - x, 0.0)
    };
    (offset.0.abs().max(offset.1.abs()) <= reach).then_some(offset)
}

pub(crate) fn center_snap(
    island: Area,
    screens: &[DropScreen],
    index: usize,
    collapsed: bool,
) -> Option<CenterSnap> {
    let screen = screens.get(index)?;
    let outer = |edge| is_outer(edge, screen.frame, screens.iter().map(|other| other.frame));
    let edge = hint_for(
        island,
        screen.work,
        screen.top,
        EDGE_SNAP_DISTANCE * screen.scale,
        collapsed,
        outer,
    )?;
    centered(island, screen, edge)
}

fn centered(island: Area, screen: &DropScreen, edge: Edge) -> Option<CenterSnap> {
    let reach = CENTER_SNAP_DISTANCE * screen.scale;
    let (dx, dy) = center_offset(island, screen.work, edge, reach)?;
    Some(CenterSnap {
        edge,
        offset: (dx.round() as i32, dy.round() as i32),
    })
}

fn top_snap(island: Area, screen: &DropScreen) -> Option<CenterSnap> {
    let near = screen
        .top
        .near(island.top, EDGE_SNAP_DISTANCE * screen.scale);
    near.then(|| centered(island, screen, Edge::Top)).flatten()
}

pub fn drag_snap(
    stage: &Stage,
    screens: &[Screen],
    window: Rect,
) -> Option<(usize, Option<CenterSnap>)> {
    let island = island_area(window.into(), stage);
    let screens = drop_screens(stage, screens);
    let index = screen_under(island, &screens)?;
    let snap = if stage.only_top {
        top_snap(island, &screens[index])
    } else {
        center_snap(island, &screens, index, stage.is_collapsed())
    };
    Some((index, snap))
}

pub fn aligned_drag(stage: &Stage, screens: &[Screen], window: Rect) -> (i32, i32) {
    let (dx, dy) = drag_snap(stage, screens, window)
        .and_then(|(_, snap)| snap)
        .map_or((0, 0), |snap| snap.offset);
    (window.left + dx, window.top + dy)
}

pub fn drag_hint(stage: &Stage, screens: &[Screen], window: Rect) -> Option<DragHint> {
    let area = Area::from(window);
    let island = island_area(area, stage);
    let (x, y) = island.rounded_center();
    let index = screen_at((x, y), screens).or_else(|| {
        screen_below(
            (f64::from(x), f64::from(y)),
            screens.iter().map(|screen| screen.frame),
        )
    })?;
    let screen = &screens[index];
    let top = screen.top_edge(under_menu_bar(stage, screen));
    let snap = EDGE_SNAP_DISTANCE * screen.scale;
    let outer = |edge| is_outer_edge(edge, screen, screens);
    let edge = hint_for(island, screen.work, top, snap, stage.is_collapsed(), outer)?;
    let scale = area.width / stage.window_width();
    Some(DragHint {
        edge,
        offset: hint_offset(edge, screen.work, top, (area.left, area.top), scale),
    })
}

fn drag_align(stage: &Stage, window: Rect) -> (StageAlign, (i32, i32)) {
    if stage.side().is_some() {
        return (StageAlign::default(), (0, 0));
    }
    let (width, height) = (f64::from(window.width), f64::from(window.height));
    let scale = (width / stage.window_width().max(1.0)).max(0.1);
    let (base_width, base_height) = stage.base_size();
    let island_width = base_width * stage.active_scale() * scale;
    let island_height = base_height * stage.active_scale() * scale;
    let x = shell_left(stage, width, island_width, scale) + island_width / 2.0 - width / 2.0;
    let y = if stage.attached_edge == Some(Edge::Bottom) {
        0.0
    } else {
        shell_top(stage, height, island_height, scale)
    };
    let align = StageAlign {
        anchor_x: x / scale,
        anchor_y: y / scale,
        clamp_x: false,
        clamp_y: false,
        ..stage.align
    };
    (align, (x.round() as i32, y.round() as i32))
}

pub fn begin_drag(stage: &Stage, window: Rect) -> Option<Stage> {
    if stage.tucked || stage.dragging {
        return None;
    }
    let (align, shift) = drag_align(stage, window);
    let mut dragged = Stage {
        align,
        drag_shift: shift,
        position: Some(Position::at(window.left + shift.0, window.top + shift.1)),
        out_at_top: false,
        dragging: true,
        dimmed: false,
        attached_edge: stage.attached_edge.filter(|edge| *edge != Edge::Top),
        ..*stage
    };
    dragged.taskbar.panel = None;
    Some(dragged)
}

pub fn drag_moved(stage: &Stage, (left, top): (i32, i32)) -> Stage {
    if !stage.dragging || stage.tucked {
        return *stage;
    }
    Stage {
        position: Some(Position::at(
            left + stage.drag_shift.0,
            top + stage.drag_shift.1,
        )),
        ..*stage
    }
}

pub fn drag_at_scale(stage: &Stage, window: Rect, scale: f64) -> (Stage, Rect) {
    let (width, height) = (f64::from(window.width), f64::from(window.height));
    let from = (width / stage.window_width().max(1.0)).max(0.1);
    let shift = |scale: f64| (stage.align.anchor_x * scale, stage.align.anchor_y * scale);
    let (before, after) = (shift(from), shift(scale));
    let by = scale / from;
    let middle = f64::from(window.left) + width / 2.0 + before.0;
    let top = f64::from(window.top) + before.1;
    let next = Rect::new(
        (middle - after.0 - width * by / 2.0).round() as i32,
        (top - after.1).round() as i32,
        (width * by).round() as i32,
        (height * by).round() as i32,
    );
    let drag_shift = (after.0.round() as i32, after.1.round() as i32);
    let moved = Stage {
        drag_shift,
        ..*stage
    };
    (drag_moved(&moved, (next.left, next.top)), next)
}

struct Drop<'a> {
    stage: Stage,
    screens: &'a [Screen],
    primary: usize,
    size: (f64, f64),
    window_scale: f64,
}

impl Drop<'_> {
    fn island_at(&self, position: Position, width: f64) -> Area {
        island_area(
            Area::new(
                f64::from(position.x),
                f64::from(position.y),
                width,
                self.size.1,
            ),
            &self.stage,
        )
    }

    fn landed(&self, position: Position, edge: Option<Edge>) -> Stage {
        Stage {
            position: Some(position),
            attached_edge: edge,
            bottom_tuck_clipped: false,
            ..self.stage
        }
    }

    fn on_side(&self, position: Position) -> Option<Stage> {
        let stage_width = self.stage.window_width();
        let index = dropped_on(
            self.off_the_edge(position),
            self.screens,
            stage_width,
            self.window_scale,
        )?;
        let screen = &self.screens[index];
        let island = self.island_at(position, stage_width * screen.scale);
        let edge = near_side(
            island.left,
            island.width,
            screen.work,
            EDGE_SNAP_DISTANCE * screen.scale,
        )?;
        if !is_outer_edge(edge, screen, self.screens) {
            return None;
        }
        let along = along_for(island.center().1, screen.work);
        Some(self.landed(side_position(&self.stage, screen, edge, along), Some(edge)))
    }

    fn on_bottom(&self, position: Position) -> Option<Stage> {
        let island = self.island_at(position, self.size.0);
        let screen = &self.screens[screen_at(island.rounded_center(), self.screens)?];
        if !near_bottom(
            island.bottom(),
            screen.work,
            EDGE_SNAP_DISTANCE * screen.scale,
        ) {
            return None;
        }
        let docked = Position {
            edge: Some(Edge::Bottom),
            screen: Some(screen.mark()),
            ..Position::at(position.x, nominal_bottom_y(screen))
        };
        let bottom_tuck_clipped = !is_outer_edge(Edge::Bottom, screen, self.screens);
        Some(Stage {
            bottom_tuck_clipped,
            ..self.landed(docked, Some(Edge::Bottom))
        })
    }

    fn off_the_edge(&self, position: Position) -> Position {
        if self.stage.attached_edge == Some(Edge::Bottom) {
            let top = self.island_at(position, self.size.0).top;
            Position::at(position.x, top.round() as i32)
        } else if self.stage.side().is_some() {
            let width = self.stage.window_width() * self.window_scale;
            let (center, _) = self.island_at(position, width).center();
            Position::at((center - width / 2.0).round() as i32, position.y)
        } else {
            position
        }
    }

    fn pulled_in(&self, position: Position) -> Option<(Position, usize)> {
        let stage_width = self.stage.window_width();
        let (x, y) = position.center(stage_width, self.window_scale);
        let inside = |frame: Rect| {
            let across = x.clamp(f64::from(frame.left), f64::from(frame.right() - 1));
            let down = y.clamp(f64::from(frame.top), f64::from(frame.bottom() - 1));
            (across, down)
        };
        let far = |frame: Rect| {
            let (across, down) = inside(frame);
            (across - x).hypot(down - y)
        };
        let usable = |index: &usize| self.screens[*index].frame.is_usable();
        let index = (0..self.screens.len())
            .filter(usable)
            .min_by(|one, other| {
                far(self.screens[*one].frame).total_cmp(&far(self.screens[*other].frame))
            })?;
        let screen = &self.screens[index];
        let (across, down) = inside(screen.frame);
        let left = across - stage_width * screen.scale / 2.0;
        let top = down - COLLAPSED_HEIGHT * screen.scale / 2.0;
        Some((Position::at(left.ceil() as i32, top.ceil() as i32), index))
    }

    fn at_top_or_free(&self, position: Position) -> Stage {
        let stage_width = self.stage.window_width();
        let below = || {
            let x = f64::from(position.x) + stage_width * self.window_scale / 2.0;
            let y = f64::from(position.y) + COLLAPSED_HEIGHT * self.window_scale / 2.0;
            screen_below((x, y), self.screens.iter().map(|screen| screen.frame))
        };
        let (position, index) =
            match dropped_on(position, self.screens, stage_width, self.window_scale).or_else(below)
            {
                Some(index) => (position, index),
                None => match self.pulled_in(position).filter(|_| self.stage.only_top) {
                    Some(pulled) => pulled,
                    None => return self.landed(position, None),
                },
            };
        let screen = &self.screens[index];
        let top = screen.top_edge(under_menu_bar(&self.stage, screen));
        let y = top.snapped(position.y, EDGE_SNAP_DISTANCE * screen.scale);
        let at_top = y == top.y;
        let is_home = || home_screen(&self.stage, self.screens, self.primary) == Some(index);
        if at_top
            && self.stage.snaps_home
            && is_home()
            && near_home(
                position.x,
                stage_width * screen.scale,
                screen.frame,
                HOME_DISTANCE * screen.scale,
            )
        {
            return self.stage.sent_home();
        }
        let position = Position::at(position.x, y);
        let mark = dropped_mark(position, self.screens, stage_width, self.window_scale);
        self.landed(
            Position {
                screen: mark,
                ..position
            },
            at_top.then_some(Edge::Top),
        )
    }
}

pub fn drop_island(
    stage: &Stage,
    screens: &[Screen],
    primary: usize,
    window: Rect,
    window_scale: f64,
) -> Stage {
    if !stage.dragging {
        return *stage;
    }
    let (dx, dy) = stage.drag_shift;
    let shifted = Rect {
        left: window.left + dx,
        top: window.top + dy,
        ..window
    };
    let drop = Drop {
        stage: Stage {
            align: StageAlign::default(),
            drag_shift: (0, 0),
            dragging: false,
            ..*stage
        },
        screens,
        primary,
        size: (f64::from(window.width), f64::from(window.height)),
        window_scale,
    };
    let (x, y) = aligned_drag(&drop.stage, screens, shifted);
    let position = Position::at(x, y);
    let on_side = || {
        if drop.stage.is_collapsed() {
            drop.on_side(position)
        } else {
            None
        }
    };
    if drop.stage.only_top {
        return drop.at_top_or_free(position);
    }
    on_side()
        .or_else(|| drop.on_bottom(position))
        .unwrap_or_else(|| drop.at_top_or_free(drop.off_the_edge(position)))
}

pub fn lifted_position(stage: &Stage, screens: &[Screen], window: Rect, scale: f64, y: i32) -> Position {
    let width = stage.window_width();
    let position = Position::at(window.left + stage.drag_shift.0, y);
    let screen = dropped_mark(position, screens, width, scale);
    position_to_save(Position { screen, ..position }, width, scale)
}

pub fn drop_on_taskbar(
    stage: &Stage,
    screens: &[Screen],
    index: usize,
    along: Option<f64>,
) -> Option<Stage> {
    let screen = screens
        .get(index)
        .filter(|_| stage.dragging && stage.taskbar.supported)?;
    let position = Position {
        taskbar: true,
        along,
        ..bottom_position(stage, screen)
    };
    Some(Stage {
        position: Some(position),
        dragging: false,
        drag_shift: (0, 0),
        ..*stage
    })
}
