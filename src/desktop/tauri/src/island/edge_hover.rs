use super::geometry::{cursor_on_island, island_rect};
use super::state::IslandWindowState;

const GAP_REACH: f64 = 20.0;
const JUST_LEFT_POLLS: u32 = 8;

pub(super) type StageRect = (f64, f64, f64, f64);

#[derive(Clone, Copy)]
struct Strip {
    stage: StageRect,
    state: IslandWindowState,
}

impl Strip {
    fn holds(self, stage: StageRect, state: IslandWindowState, (x, y): (f64, f64)) -> bool {
        let (left, top, width, height) = self.stage;
        if cursor_on_island(left, top, width, height, x, y, self.state) {
            return true;
        }
        let strip = island_rect(left, top, width, height, self.state);
        let shown = island_rect(stage.0, stage.1, stage.2, stage.3, state);
        let (strip_bottom, shown_bottom) = (strip.top + strip.height, shown.top + shown.height);
        let reach = GAP_REACH * stage.2 / state.effective_stage_width();
        let on_shown = y >= shown.top && y <= shown_bottom;
        let between = y >= strip.top.min(shown.top) && y <= strip_bottom.max(shown_bottom);
        let near_strip = y >= strip.top - reach && y <= strip_bottom + reach;
        x >= shown.left && x <= shown.left + shown.width && (on_shown || (between && near_strip))
    }
}

#[derive(Default)]
pub(super) struct EdgeHover {
    strip: Option<Strip>,
    parked_at: Option<(f64, f64)>,
    was_tucked: bool,
    on_island: bool,
    hovering: bool,
    polls_off_strip: u32,
    from_strip: bool,
}

impl EdgeHover {
    pub(super) fn poll(
        &mut self,
        state: IslandWindowState,
        on_island: bool,
        stage: Option<StageRect>,
        cursor: Option<(f64, f64)>,
    ) -> bool {
        let (Some(stage), Some(cursor)) = (stage, cursor) else {
            self.strip = None;
            self.on_island = on_island;
            self.hovering = on_island;
            return on_island;
        };
        if state.is_tucked {
            if !self.was_tucked {
                self.parked_at = Some(cursor);
                self.hovering &= self.on_island;
            }
            if self.parked_at != Some(cursor) {
                self.parked_at = None;
            }
            self.strip = (!state.pointer_passthrough()).then_some(Strip { stage, state });
            self.hovering = on_island && (self.hovering || self.parked_at.is_none());
            self.polls_off_strip = if self.hovering { 0 } else { self.polls_off_strip.saturating_add(1) };
            self.from_strip = false;
        } else {
            if self.was_tucked {
                self.from_strip = self.strip.is_some() && self.polls_off_strip <= JUST_LEFT_POLLS;
            }
            self.parked_at = None;
            self.strip = self.strip.filter(|_| !state.is_dragging && !state.pointer_passthrough());
            self.hovering = on_island || (self.hovering && self.strip.is_some_and(|strip| strip.holds(stage, state, cursor)));
            if !self.hovering {
                self.strip = None;
            }
        }
        self.was_tucked = state.is_tucked;
        self.on_island = on_island;
        self.hovering
    }

    pub(super) fn forget(&mut self) {
        self.strip = None;
        self.hovering = false;
        self.from_strip = false;
    }

    pub(super) fn catches_press(&self, landing: Option<StageRect>, state: IslandWindowState, cursor: Option<(f64, f64)>) -> bool {
        let (Some((left, top, width, height)), Some((x, y))) = (landing, cursor) else {
            return false;
        };
        self.from_strip && ((self.hovering && self.strip.is_some()) || cursor_on_island(left, top, width, height, x, y, state))
    }

    pub(super) fn parked(&self) -> bool {
        self.parked_at.is_some() && !self.hovering
    }
}

#[cfg(test)]
#[path = "edge_hover_tests.rs"]
mod tests;
