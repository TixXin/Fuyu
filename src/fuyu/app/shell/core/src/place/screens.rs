use super::edges::{TopEdge, nominal_bottom_y};
use super::hit::island_area;
use super::notch::Notch;
use super::side::side_origin;
use super::size::{COLLAPSED_HEIGHT, STAGE_WIDTH};
use super::state::Stage;
use super::types::{Area, Edge, MonitorFollow, Position, Rect, ScreenMark};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Screen {
    pub id: u32,
    pub frame: Rect,
    pub work: Rect,
    pub scale: f64,
    pub notch: Option<Notch>,
}

pub fn screen_id(name: Option<&str>) -> u32 {
    name.map_or(0, |name| {
        name.bytes().fold(0x811c_9dc5, |hash, byte| {
            (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
        })
    })
}

impl Screen {
    pub const fn new(id: u32, frame: Rect, work: Rect, scale: f64) -> Self {
        Self {
            id,
            frame,
            work,
            scale,
            notch: None,
        }
    }

    pub const fn mark(&self) -> ScreenMark {
        ScreenMark {
            id: self.id,
            left: self.frame.left,
            top: Some(self.frame.top),
            width: self.frame.width,
            scale: self.scale,
        }
    }

    pub fn top_edge(&self, under_menu_bar: bool) -> TopEdge {
        TopEdge::new(self.frame.top, self.work.top, under_menu_bar)
    }

    fn same_place(&self, mark: ScreenMark) -> bool {
        (self.frame.left, self.frame.width) == (mark.left, mark.width)
            && mark.top.is_none_or(|top| top == self.frame.top)
    }

    fn keeps_a_side(&self, mark: ScreenMark) -> bool {
        let same_right = self.frame.left < 0 && self.frame.right() == mark.left + mark.width;
        (self.frame.left == mark.left || same_right)
            && mark.top.is_none_or(|top| top == self.frame.top)
    }

    fn holds(&self, position: Position, stage_width: f64) -> bool {
        let (x, y) = position.center(stage_width, self.scale);
        x >= f64::from(self.frame.left)
            && x < f64::from(self.frame.right())
            && y >= f64::from(self.frame.top)
            && y < f64::from(self.frame.bottom())
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AbsentPosition {
    position: Position,
    stage_width: f64,
}

impl AbsentPosition {
    pub(crate) fn is(self, position: Position) -> bool {
        self.position == position
    }
}

pub(crate) fn half_stage(width: f64, scale: f64) -> i32 {
    (width * scale / 2.0).round() as i32
}

fn id_is_unique(id: u32, screens: &[Screen]) -> bool {
    id != 0 && screens.iter().filter(|screen| screen.id == id).count() == 1
}

fn mark_among(screen: &Screen, screens: &[Screen]) -> ScreenMark {
    ScreenMark {
        id: if id_is_unique(screen.id, screens) {
            screen.id
        } else {
            0
        },
        ..screen.mark()
    }
}

fn is_changed_twin(screen: &Screen, mark: ScreenMark, screens: &[Screen]) -> bool {
    let twins = || {
        screens
            .iter()
            .filter(|other| screen.id != 0 && other.id == screen.id)
    };
    twins().count() > 1
        && screen.keeps_a_side(mark)
        && twins().filter(|twin| twin.keeps_a_side(mark)).count() == 1
}

fn can_adopt(previous: Option<ScreenMark>, screen: &Screen, screens: &[Screen]) -> bool {
    match previous {
        None => true,
        Some(mark) if mark.id == 0 => {
            screen.same_place(mark) || is_changed_twin(screen, mark, screens)
        }
        Some(mark) => mark.id == screen.id,
    }
}

fn marked(mark: ScreenMark, screens: &[Screen]) -> Option<usize> {
    let only = |fits: &dyn Fn(&Screen) -> bool| {
        let mut same = (0..screens.len()).filter(|index| fits(&screens[*index]));
        same.next().filter(|_| same.next().is_none())
    };
    if mark.id == 0 {
        return only(&|screen| screen.same_place(mark))
            .or_else(|| only(&|screen| is_changed_twin(screen, mark, screens)));
    }
    only(&|screen| screen.id == mark.id)
        .or_else(|| only(&|screen| screen.id == mark.id && screen.same_place(mark)))
        .or_else(|| only(&|screen| screen.id == mark.id && is_changed_twin(screen, mark, screens)))
}

pub fn screen_for(position: Position, screens: &[Screen], stage_width: f64) -> Option<usize> {
    position
        .screen
        .filter(|_| position.is_docked())
        .and_then(|mark| marked(mark, screens))
        .or_else(|| holding_by_mark(position, screens, stage_width))
}

fn holding_by_mark(position: Position, screens: &[Screen], stage_width: f64) -> Option<usize> {
    let holds = |index: &usize| screens[*index].holds(position, stage_width);
    let pick = |likely: &dyn Fn(&Screen) -> bool| {
        (0..screens.len())
            .filter(holds)
            .find(|index| likely(&screens[*index]))
    };
    position
        .screen
        .and_then(|mark| {
            pick(&|screen| {
                screen.same_place(mark) && (screen.scale - mark.scale).abs() < f64::EPSILON
            })
            .or_else(|| pick(&|screen| screen.same_place(mark)))
            .or_else(|| {
                id_is_unique(mark.id, screens)
                    .then(|| pick(&|screen| screen.id == mark.id))
                    .flatten()
            })
        })
        .or_else(|| (0..screens.len()).find(holds))
}

pub(crate) fn dropped_on(
    position: Position,
    screens: &[Screen],
    stage_width: f64,
    window_scale: f64,
) -> Option<usize> {
    let holds = |index: &usize| screens[*index].holds(position, stage_width);
    (0..screens.len())
        .filter(holds)
        .find(|index| screens[*index].scale == window_scale)
        .or_else(|| (0..screens.len()).find(holds))
}

pub(crate) fn dropped_mark(
    position: Position,
    screens: &[Screen],
    stage_width: f64,
    window_scale: f64,
) -> Option<ScreenMark> {
    dropped_on(position, screens, stage_width, window_scale)
        .map(|index| mark_among(&screens[index], screens))
}

fn docked_on(
    position: Position,
    screen: &Screen,
    screens: &[Screen],
    stage_width: f64,
) -> Position {
    let stage_px = (stage_width * screen.scale).round() as i32;
    let here = screen.mark();
    let adopt = can_adopt(position.screen, screen, screens);
    let track_here = adopt || position.screen.is_some_and(|mark| mark.id != 0);
    let (x, y) = match position.side() {
        Some((edge, along)) => side_origin(
            edge,
            along,
            screen.work,
            stage_px,
            COLLAPSED_HEIGHT * screen.scale,
        ),
        None => {
            let moved = position.screen.filter(|_| track_here).filter(|mark| {
                (mark.left, mark.width, mark.scale) != (here.left, here.width, here.scale)
            });
            let x = moved.map_or(position.x, |mark| {
                let center = f64::from(position.x) + stage_width * mark.scale / 2.0;
                let along = ((center - f64::from(mark.left)) / f64::from(mark.width.max(1)))
                    .clamp(0.0, 1.0);
                let kept = f64::from(here.left) + along * f64::from(here.width);
                (kept - stage_width * here.scale / 2.0).round() as i32
            });
            (x, nominal_bottom_y(screen))
        }
    };
    let mark = if adopt {
        Some(mark_among(screen, screens))
    } else {
        position.screen.map(|mark| {
            if mark.id != 0 {
                ScreenMark {
                    id: mark.id,
                    ..here
                }
            } else {
                mark
            }
        })
    };
    Position {
        x,
        y,
        screen: mark,
        ..position
    }
}

pub(crate) fn settled(stage: &Stage, screens: &[Screen], stage_width: f64) -> Stage {
    if screens.is_empty() {
        return *stage;
    }
    let Some(saved) = stage.position else {
        return Stage {
            absent: None,
            ..*stage
        };
    };
    let only_top = stage.attached_edge.filter(|edge| *edge == Edge::Top);
    let saved_width = stage
        .absent
        .filter(|absent| absent.is(saved))
        .map_or(stage_width, |absent| absent.stage_width);
    let Some(index) = screen_for(saved, screens, saved_width) else {
        return Stage {
            absent: Some(AbsentPosition {
                position: saved,
                stage_width: saved_width,
            }),
            attached_edge: only_top,
            ..*stage
        };
    };
    let screen = &screens[index];
    let mut position = if saved.is_docked() {
        docked_on(saved, screen, screens, saved_width)
    } else if can_adopt(saved.screen, screen, screens) {
        Position {
            screen: Some(mark_among(screen, screens)),
            ..saved
        }
    } else {
        saved
    };
    if position.side().is_none() {
        position.x += half_stage(saved_width, screen.scale) - half_stage(stage_width, screen.scale);
    }
    Stage {
        position: Some(position),
        absent: None,
        attached_edge: if position.is_docked() {
            position.edge
        } else {
            only_top
        },
        ..*stage
    }
}

pub fn settle(stage: &Stage, screens: &[Screen]) -> Stage {
    if stage.dragging {
        *stage
    } else {
        settled(stage, screens, stage.window_width())
    }
}

pub(crate) fn to_save_again(before: &Stage, after: &Stage) -> Option<Position> {
    let id = |position: Position| position.screen.map(|mark| mark.id);
    after
        .placed_position()
        .filter(|position| before.position.and_then(id) != id(*position))
}

fn shifted(position: Position, shift: i32) -> Position {
    if position.side().is_some() {
        position
    } else {
        Position {
            x: position.x + shift,
            ..position
        }
    }
}

pub(crate) fn shift_position(stage: &Stage, shift: i32) -> Stage {
    match stage.placed_position() {
        Some(position) => Stage {
            position: Some(shifted(position, shift)),
            ..*stage
        },
        None => *stage,
    }
}

pub(crate) fn shift_between(
    stage: &Stage,
    screens: &[Screen],
    previous: f64,
    next: f64,
) -> Option<i32> {
    let position = stage.placed_position().filter(|_| !stage.dragging)?;
    let scale = screens[screen_for(position, screens, previous)?].scale;
    Some(half_stage(previous, scale) - half_stage(next, scale))
}

pub(crate) fn widened(stage: &Stage, screens: &[Screen], width: f64) -> Stage {
    let previous = stage.window_width();
    let shift = shift_between(stage, screens, previous, width).unwrap_or(0);
    settle(
        &Stage {
            stage_width: width,
            ..shift_position(stage, shift)
        },
        screens,
    )
}

pub fn position_to_save(position: Position, stage_width: f64, window_scale: f64) -> Position {
    let scale = position.screen.map_or(window_scale, |screen| screen.scale);
    shifted(
        position,
        half_stage(stage_width, scale) - half_stage(STAGE_WIDTH, scale),
    )
}

pub(crate) fn screen_at(point: (i32, i32), screens: &[Screen]) -> Option<usize> {
    screens
        .iter()
        .position(|screen| screen.frame.contains(point))
}

pub fn home_screen(stage: &Stage, screens: &[Screen], primary: usize) -> Option<usize> {
    stage
        .followed_monitor
        .filter(|_| stage.monitor_follow != MonitorFollow::Primary)
        .and_then(|point| screen_at(point, screens))
        .or_else(|| {
            (!screens.is_empty()).then_some(if primary < screens.len() { primary } else { 0 })
        })
}

pub fn chosen_screen(stage: &Stage, screens: &[Screen], primary: usize) -> Option<usize> {
    stage
        .placed_position()
        .and_then(|position| screen_for(position, screens, stage.window_width()))
        .or_else(|| home_screen(stage, screens, primary))
}

pub fn island_screen(window: Rect, stage: &Stage, screens: &[Screen]) -> Option<usize> {
    stage
        .placed_position()
        .filter(|_| !stage.dragging)
        .and_then(|position| screen_for(position, screens, stage.window_width()))
        .or_else(|| shows_most(window, stage, screens))
}

fn shows_most(window: Rect, stage: &Stage, screens: &[Screen]) -> Option<usize> {
    let window = Rect {
        width: window.width.max(1),
        height: window.height.max(1),
        ..window
    };
    let island = island_area(window.into(), stage);
    let mut most = None;
    for (index, screen) in screens.iter().enumerate() {
        let shown = overlap(island, screen.frame.into());
        if shown > most.map_or(0.0, |(_, area)| area) {
            most = Some((index, shown));
        }
    }
    most.map(|(index, _)| index)
}

fn overlap(island: Area, screen: Area) -> f64 {
    let across = island.right().min(screen.right()) - island.left.max(screen.left);
    let down = island.bottom().min(screen.bottom()) - island.top.max(screen.top);
    across.max(0.0) * down.max(0.0)
}
