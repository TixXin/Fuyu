use super::geometry::{cursor_on_island, island_rect};
use super::state::IslandWindowState;

const GAP_SLACK: f64 = 2.0;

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
        let widest_gap = (state.margin_y + GAP_SLACK) * stage.2 / state.effective_stage_width();
        (shown.top - strip_bottom).max(strip.top - shown_bottom) <= widest_gap
            && x >= shown.left
            && x <= shown.left + shown.width
            && y >= strip.top.min(shown.top)
            && y <= strip_bottom.max(shown_bottom)
    }
}

#[derive(Default)]
pub(super) struct EdgeHover {
    strip: Option<Strip>,
    parked_at: Option<(f64, f64)>,
    was_tucked: bool,
    on_island: bool,
    hovering: bool,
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
        } else {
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

    pub(super) fn parked(&self) -> bool {
        self.parked_at.is_some() && !self.hovering
    }
}

#[cfg(test)]
#[path = "edge_hover_tests.rs"]
mod tests;
