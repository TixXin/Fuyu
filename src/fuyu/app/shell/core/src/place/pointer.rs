use std::time::Duration;

use super::state::Stage;

pub const NEAR_TICK: Duration = Duration::from_millis(12);
pub const IDLE_TICK: Duration = Duration::from_millis(48);
pub const HIDDEN_TICK: Duration = Duration::from_millis(240);

const DIM_CURSOR_MOVE_THRESHOLD: f64 = 2.0;
const GAZE_NEAR_STEP: f64 = 4.0;
const GAZE_FAR_STEP: f64 = 24.0;

pub fn should_ignore_cursor(stage: &Stage, inside: bool, on_popup: bool) -> bool {
    if stage.game_strip_passthrough() {
        return true;
    }
    if on_popup {
        return false;
    }
    stage.dimmed_passthrough() || !inside
}

pub fn hover_inside(stage: &Stage, inside: bool) -> bool {
    inside && !stage.pointer_passthrough()
}

pub fn pointer_tick(visible: bool, active: bool) -> Duration {
    match (visible, active) {
        (false, _) => HIDDEN_TICK,
        (true, true) => NEAR_TICK,
        (true, false) => IDLE_TICK,
    }
}

pub fn gaze_point((x, y): (f64, f64), near_stage: bool) -> (f64, f64) {
    let step = if near_stage {
        GAZE_NEAR_STEP
    } else {
        GAZE_FAR_STEP
    };
    ((x / step).round() * step, (y / step).round() * step)
}

#[derive(Clone, Copy, Debug, Default)]
pub struct DimWake {
    active: bool,
    parked_near: bool,
    last_near: bool,
    dimmed_at: Option<(f64, f64)>,
}

impl DimWake {
    pub fn poll(&mut self, dimmed: bool, near: bool, cursor: Option<(f64, f64)>) -> bool {
        if !dimmed {
            *self = Self {
                last_near: near,
                ..Self::default()
            };
            return false;
        }
        let was_near = std::mem::replace(&mut self.last_near, near);
        if !self.active {
            if near && !was_near {
                return true;
            }
            self.active = true;
            self.parked_near = near;
            self.dimmed_at = cursor;
            return false;
        }
        if !near {
            self.parked_near = false;
            return false;
        }
        let woke = !self.parked_near || self.moved_since_dimming(cursor);
        if woke {
            *self = Self {
                last_near: near,
                ..Self::default()
            };
        }
        woke
    }

    fn moved_since_dimming(&self, cursor: Option<(f64, f64)>) -> bool {
        cursor
            .zip(self.dimmed_at)
            .is_some_and(|((x, y), (from_x, from_y))| {
                (x - from_x).hypot(y - from_y) >= DIM_CURSOR_MOVE_THRESHOLD
            })
    }
}
