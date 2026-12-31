use std::time::{Duration, Instant};

use super::geometry::island_rect;
use super::state::{Edge, IslandMode, IslandWindowState};

pub(crate) const ISLAND_EDGE_PUSH_EVENT: &str = "island-edge-push";

const EDGE_BAND_PX: f64 = 3.0;
const LEAVE_BAND_PX: f64 = 16.0;
const X_PAD_PX: f64 = 16.0;
const DWELL_DURATION: Duration = Duration::from_millis(280);
const DOUBLE_TAP_MIN_GAP: Duration = Duration::from_millis(60);
const DOUBLE_TAP_MAX_WINDOW: Duration = Duration::from_millis(650);

pub(super) type StageRect = (f64, f64, f64, f64);

#[derive(Default)]
pub(super) struct EdgePush {
    on_edge: bool,
    fired: bool,
    entered_at: Option<Instant>,
    last_tap_at: Option<Instant>,
    last_left_at: Option<Instant>,
}

impl EdgePush {
    pub(super) fn forget(&mut self) {
        self.on_edge = false;
        self.fired = false;
        self.entered_at = None;
        self.last_tap_at = None;
        self.last_left_at = None;
    }

    pub(super) fn poll(
        &mut self,
        state: IslandWindowState,
        stage: Option<StageRect>,
        cursor: Option<(f64, f64)>,
        button_down: bool,
        now: Instant,
    ) -> bool {
        if !matches!(state.mode, IslandMode::Collapsed)
            || state.is_tucked
            || state.is_dragging
            || state.pointer_passthrough()
            || state.side().is_some()
            || button_down
        {
            self.forget();
            return false;
        }
        let (Some((left, top, width, height)), Some((cx, cy))) = (stage, cursor) else {
            self.forget();
            return false;
        };
        let px_scale = (width / state.effective_stage_width()).max(0.1);
        let rect = island_rect(left, top, width, height, state);
        let x_pad = X_PAD_PX * px_scale;
        let in_x = cx >= rect.left - x_pad && cx <= rect.left + rect.width + x_pad;
        let band = EDGE_BAND_PX * px_scale;
        let leave = LEAVE_BAND_PX * px_scale;
        let (at_edge, far_from_edge) = if state.attached_edge == Some(Edge::Bottom) {
            let edge_y = top + height;
            (
                cy >= edge_y - band && cy <= edge_y + band,
                cy < edge_y - leave || cy > edge_y + leave || !in_x,
            )
        } else {
            let gap = if state.custom_position.is_none() {
                state.margin_y * px_scale
            } else {
                0.0
            };
            let edge_y = top - gap;
            (
                cy >= edge_y - band && cy <= edge_y + band,
                cy > edge_y + leave || cy < edge_y - leave || !in_x,
            )
        };
        let in_edge = in_x && at_edge;

        if in_edge {
            if !self.on_edge {
                self.on_edge = true;
                self.entered_at = Some(now);
                let is_double_tap = !self.fired
                    && self
                        .last_tap_at
                        .is_some_and(|first| now.saturating_duration_since(first) <= DOUBLE_TAP_MAX_WINDOW)
                    && self
                        .last_left_at
                        .is_some_and(|left_at| now.saturating_duration_since(left_at) >= DOUBLE_TAP_MIN_GAP);
                if is_double_tap {
                    self.fired = true;
                    self.last_tap_at = None;
                    self.last_left_at = None;
                    return true;
                }
                if !self.fired {
                    self.last_tap_at = Some(now);
                    self.last_left_at = None;
                }
                return false;
            }
            if !self.fired
                && self
                    .entered_at
                    .is_some_and(|at| now.saturating_duration_since(at) >= DWELL_DURATION)
            {
                self.fired = true;
                self.last_tap_at = None;
                self.last_left_at = None;
                return true;
            }
            return false;
        }

        if far_from_edge {
            if self.on_edge {
                self.on_edge = false;
                self.entered_at = None;
                if self.fired {
                    self.fired = false;
                    self.last_tap_at = None;
                    self.last_left_at = None;
                } else {
                    self.last_left_at = Some(now);
                }
            } else if self
                .last_tap_at
                .is_some_and(|first| now.saturating_duration_since(first) > DOUBLE_TAP_MAX_WINDOW)
            {
                self.last_tap_at = None;
                self.last_left_at = None;
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn top_state(margin_y: f64) -> IslandWindowState {
        IslandWindowState {
            mode: IslandMode::Collapsed,
            attached_edge: Some(Edge::Top),
            margin_y,
            collapsed_scale: 1.0,
            stage_logical_width: 820.0,
            ..IslandWindowState::default()
        }
    }

    #[test]
    fn dwell_at_top_edge_fires_once_and_resets_after_leaving() {
        let mut push = EdgePush::default();
        let state = top_state(0.0);
        let stage = Some((100.0, 0.0, 820.0, 460.0));
        let start = Instant::now();
        assert!(!push.poll(state, stage, Some((510.0, 1.0)), false, start));
        assert!(!push.poll(state, stage, Some((510.0, 1.0)), false, start + Duration::from_millis(200)));
        assert!(push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(280)));
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(600)));
        assert!(!push.poll(state, stage, Some((510.0, 40.0)), false, start + Duration::from_millis(700)));
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(800)));
        assert!(push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(1080)));
    }

    #[test]
    fn double_tap_at_top_edge_fires_within_window() {
        let mut push = EdgePush::default();
        let state = top_state(0.0);
        let stage = Some((100.0, 0.0, 820.0, 460.0));
        let start = Instant::now();
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start));
        assert!(!push.poll(state, stage, Some((510.0, 30.0)), false, start + Duration::from_millis(40)));
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(80)));
        assert!(!push.poll(state, stage, Some((510.0, 30.0)), false, start + Duration::from_millis(120)));
        assert!(push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(250)));
    }

    #[test]
    fn slow_reentry_does_not_trigger_double_tap() {
        let mut push = EdgePush::default();
        let state = top_state(0.0);
        let stage = Some((100.0, 0.0, 820.0, 460.0));
        let start = Instant::now();
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start));
        assert!(!push.poll(state, stage, Some((510.0, 30.0)), false, start + Duration::from_millis(80)));
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(800)));
    }

    #[test]
    fn pill_margin_tracks_screen_top_and_ignores_tab_hover() {
        let mut push = EdgePush::default();
        let state = top_state(10.0);
        let stage = Some((100.0, 10.0, 820.0, 460.0));
        let start = Instant::now();
        assert!(!push.poll(state, stage, Some((510.0, 20.0)), false, start));
        assert!(!push.poll(state, stage, Some((510.0, 20.0)), false, start + Duration::from_millis(400)));
        assert!(!push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(500)));
        assert!(push.poll(state, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(790)));
    }

    #[test]
    fn bottom_edge_and_button_down_behave_correctly() {
        let mut push = EdgePush::default();
        let state = IslandWindowState {
            attached_edge: Some(Edge::Bottom),
            ..top_state(0.0)
        };
        let stage = Some((100.0, 620.0, 820.0, 460.0));
        let start = Instant::now();
        assert!(!push.poll(state, stage, Some((510.0, 1080.0)), true, start));
        assert!(!push.poll(state, stage, Some((510.0, 1080.0)), true, start + Duration::from_millis(400)));
        assert!(!push.poll(state, stage, Some((510.0, 1079.0)), false, start + Duration::from_millis(500)));
        assert!(push.poll(state, stage, Some((510.0, 1080.0)), false, start + Duration::from_millis(780)));
    }

    #[test]
    fn ignores_outside_x_span_and_expanded_or_tucked_states() {
        let mut push = EdgePush::default();
        let stage = Some((100.0, 0.0, 820.0, 460.0));
        let start = Instant::now();
        let state = top_state(0.0);
        assert!(!push.poll(state, stage, Some((120.0, 0.0)), false, start));
        assert!(!push.poll(state, stage, Some((120.0, 0.0)), false, start + Duration::from_millis(400)));
        let tucked = IslandWindowState { is_tucked: true, ..state };
        assert!(!push.poll(tucked, stage, Some((510.0, 0.0)), false, start));
        assert!(!push.poll(tucked, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(400)));
        let expanded = IslandWindowState { mode: IslandMode::Expanded, ..state };
        assert!(!push.poll(expanded, stage, Some((510.0, 0.0)), false, start));
        assert!(!push.poll(expanded, stage, Some((510.0, 0.0)), false, start + Duration::from_millis(400)));
    }
}
