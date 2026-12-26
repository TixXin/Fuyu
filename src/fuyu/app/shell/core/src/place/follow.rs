use std::time::{Duration, Instant};

use super::edges::bottom_position;
use super::screens::{Screen, screen_at};
use super::side::{is_outer_edge, side_position};
use super::state::Stage;
use super::taskbar::keep_flag;
use super::types::{Edge, Position, Rect};

pub const FOLLOW_INTERVAL: Duration = Duration::from_millis(300);

const SETTLE_POLLS: u32 = 2;
pub(crate) const LAYOUT_COOLDOWN: Duration = Duration::from_secs(2);

#[derive(Clone, Debug, Default)]
pub(crate) struct LayoutCooldown {
    known: Option<Vec<Rect>>,
    until: Option<Instant>,
}

impl LayoutCooldown {
    pub(crate) fn settled(&mut self, layout: Vec<Rect>, now: Instant) -> bool {
        if self.known.as_ref() != Some(&layout) {
            if self.known.is_some() {
                self.until = Some(now + LAYOUT_COOLDOWN);
            }
            self.known = Some(layout);
        }
        self.until.is_none_or(|until| now >= until)
    }
}

pub(crate) fn sorted_layout(frames: impl IntoIterator<Item = Rect>) -> Vec<Rect> {
    let mut layout: Vec<Rect> = frames
        .into_iter()
        .filter(|frame| frame.is_usable())
        .collect();
    layout.sort_unstable();
    layout
}

pub(crate) fn polls_on(pending: Option<(Rect, u32)>, frame: Rect) -> u32 {
    match pending {
        Some((known, polls)) if known == frame => polls + 1,
        _ => 1,
    }
}

pub(crate) fn may_move(stage: &Stage) -> bool {
    stage.is_collapsed() && !stage.dragging
}

#[derive(Clone, Debug, Default)]
pub struct MonitorFollower {
    pending: Option<(Rect, u32)>,
    layout: LayoutCooldown,
}

impl MonitorFollower {
    pub fn poll(
        &mut self,
        stage: &Stage,
        screens: &[Screen],
        followed: Option<(i32, i32)>,
        island_screen: Option<usize>,
        now: Instant,
    ) -> Option<(i32, i32)> {
        let layout_settled = self.layout.settled(
            sorted_layout(screens.iter().map(|screen| screen.frame)),
            now,
        );
        let Some(point) = followed.filter(|_| layout_settled) else {
            self.pending = None;
            return None;
        };
        let frame = screen_at(point, screens)
            .map(|index| screens[index].frame)
            .filter(|frame| frame.is_usable())?;
        if island_screen
            .and_then(|index| screens.get(index))
            .is_some_and(|screen| screen.frame == frame)
        {
            self.pending = None;
            return None;
        }
        let seen = polls_on(self.pending, frame);
        self.pending = Some((frame, seen));
        if seen < SETTLE_POLLS || !may_move(stage) {
            return None;
        }
        self.pending = None;
        Some((frame.left + frame.width / 2, frame.top + frame.height / 2))
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }
}

pub fn follow_to(stage: &Stage, screens: &[Screen], point: (i32, i32)) -> Stage {
    let placed = stage.placed_position();
    let position = screen_at(point, screens).and_then(|index| {
        let screen = &screens[index];
        match stage.attached_edge? {
            Edge::Bottom => {
                let next = bottom_position(stage, screen);
                Some(if stage.taskbar.supported {
                    keep_flag(placed, next)
                } else {
                    next
                })
            }
            edge @ (Edge::Left | Edge::Right) => {
                let along = placed
                    .and_then(Position::side)
                    .map_or(0.5, |(_, along)| along);
                is_outer_edge(edge, screen, screens)
                    .then(|| side_position(stage, screen, edge, along))
            }
            Edge::Top => None,
        }
    });
    Stage {
        position,
        position_restored: true,
        followed_monitor: Some(point),
        ..*stage
    }
}
