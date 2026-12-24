use std::time::Duration;

use super::notch;
use super::screens::Screen;
use super::state::Stage;
use super::taskbar;
use super::types::{Edge, Mode};

pub const STAGE_WIDTH: f64 = 820.0;
pub const STAGE_HEIGHT: f64 = 460.0;
pub const STAGE_PADDING_Y: f64 = 24.0;
pub const DEFAULT_COLLAPSED_SCALE: f64 = 0.89;
pub const DEFAULT_EXPANDED_SCALE: f64 = 0.91;
pub const COLLAPSED_WIDTH: f64 = 340.0;
pub const MIN_ADJUSTED_COLLAPSED_WIDTH: f64 = 220.0;
pub const MAX_ADJUSTED_COLLAPSED_WIDTH: f64 = 520.0;
pub const COLLAPSED_HEIGHT: f64 = 38.0;
pub const MIN_COLLAPSED_HEIGHT: f64 = 28.0;
pub const MAX_GROWN_COLLAPSED_HEIGHT: f64 = 140.0;
pub const PREVIEW_HEIGHT: f64 = 86.0;
pub const MIN_PREVIEW_WIDTH: f64 = 400.0;
pub const EXPANDED_WIDTH: f64 = 560.0;
pub const MIN_EXPANDED_WIDTH: f64 = 280.0;
pub const DEFAULT_EXPANDED_HEIGHT: f64 = 320.0;
pub const MIN_EXPANDED_HEIGHT: f64 = 72.0;
pub const EXPANDED_HEIGHT_RANGE: f64 = 390.0;
pub const COLLAPSED_RADIUS: f64 = 22.0;
pub const PREVIEW_RADIUS: f64 = 24.0;
pub const EXPANDED_RADIUS: f64 = 30.0;
pub const MIN_CORNER_RADIUS: f64 = 16.0;
pub const MAX_CORNER_RADIUS: f64 = 40.0;
pub const SIDE_HANDLE_WIDTH: f64 = 12.0;
pub const SIDE_HANDLE_HEIGHT: f64 = 72.0;
pub const SIDE_HANDLE_RADIUS: f64 = 6.0;
pub const SIDE_COLUMN_WIDTH: f64 = 44.0;
pub const SIDE_COLUMN_MIN_HEIGHT: f64 = 48.0;
pub const SIDE_COLUMN_MAX_HEIGHT: f64 = 1200.0;
pub const TUCKED_EDGE_HEIGHT: f64 = 10.0;
pub const TUCKED_LINE_HEIGHT: f64 = 4.0;
pub const TUCKED_HOT_ZONE_HEIGHT: f64 = 2.0;
pub const TUCK_LIP_HEIGHT_RANGE: (f64, f64) = (2.0, 14.0);
pub const TUCK_LIP_WIDTH_RANGE: (f64, f64) = (80.0, 340.0);
pub const MIN_MOTION_SPEED: f64 = 0.5;
pub const MAX_MOTION_SPEED: f64 = 2.0;

const MAX_TOP_FILLET_RADIUS: f64 = 12.0;
const STAGE_SHRINK_DELAY_MS: f64 = 600.0;
const TUCKED_STAGE_MIN_HEIGHT: f64 = 120.0;
const TUCKED_STAGE_PAD: f64 = 48.0;

impl Mode {
    pub fn base_size(
        self,
        collapsed_width: f64,
        expanded_width: f64,
        expanded_height: f64,
    ) -> (f64, f64) {
        match self {
            Self::Collapsed => (collapsed_width, COLLAPSED_HEIGHT),
            Self::Preview => (collapsed_width.max(MIN_PREVIEW_WIDTH), PREVIEW_HEIGHT),
            Self::Expanded => (expanded_width, expanded_height),
        }
    }

    pub fn corner_radius(self) -> f64 {
        match self {
            Self::Collapsed => COLLAPSED_RADIUS,
            Self::Preview => PREVIEW_RADIUS,
            Self::Expanded => EXPANDED_RADIUS,
        }
    }
}

impl Stage {
    pub fn base_size(&self) -> (f64, f64) {
        let raw = if self.is_side_handle() {
            (SIDE_HANDLE_WIDTH, SIDE_HANDLE_HEIGHT)
        } else if self.is_side_column() {
            (SIDE_COLUMN_WIDTH, self.side_column_height)
        } else {
            match self.mode {
                Mode::Collapsed => self.collapsed_bar_size(),
                Mode::Preview => (self.preview_width, self.preview_height),
                Mode::Expanded => (self.expanded_width, self.expanded_height),
            }
        };
        self.within_work_room(raw)
    }

    fn collapsed_bar_size(&self) -> (f64, f64) {
        if let Some(notch) = self.notch {
            return notch::collapsed_size(self, notch);
        }
        if !self.tucked {
            return (self.collapsed_width, self.collapsed_height);
        }
        let width = self
            .tuck_lip_width
            .map_or(self.collapsed_width, |lip| self.collapsed_width.min(lip));
        (width, COLLAPSED_HEIGHT)
    }

    fn within_work_room(&self, (width, height): (f64, f64)) -> (f64, f64) {
        let Some((room_width, room_height)) = self.work_room.filter(|_| !self.tucked) else {
            return (width, height);
        };
        let scale = self.active_scale().max(0.1);
        (
            width.min((room_width / scale).max(1.0)),
            height.min((room_height / scale).max(1.0)),
        )
    }

    pub fn bottom_corner_radius(&self) -> f64 {
        if self.is_side_handle() {
            return SIDE_HANDLE_RADIUS;
        }
        let radius = self.mode.corner_radius() * (self.corner_radius / EXPANDED_RADIUS);
        if self.is_side_column() {
            return radius.min(SIDE_COLUMN_WIDTH / 2.0);
        }
        match self.notch.filter(|_| self.mode == Mode::Collapsed) {
            Some(notch) => notch.bottom_radius(self.tucked),
            None => radius,
        }
    }

    pub fn top_corner_radius(&self) -> f64 {
        if self.attached_edge == Some(Edge::Top) {
            0.0
        } else {
            self.bottom_corner_radius()
        }
    }

    pub fn shrink_delay(&self) -> Duration {
        stage_shrink_delay(self.motion_speed)
    }
}

pub fn grown_collapsed_height(height: f64) -> f64 {
    if height.is_finite() {
        height.clamp(MIN_COLLAPSED_HEIGHT, MAX_GROWN_COLLAPSED_HEIGHT)
    } else {
        COLLAPSED_HEIGHT
    }
}

pub fn tuck_lip(value: f64, (min, max): (f64, f64)) -> Option<f64> {
    (value.is_finite() && value > 0.0).then(|| value.clamp(min, max))
}

pub fn max_collapsed_width(scale: f64, room_width: f64) -> f64 {
    let widest =
        ((room_width.max(STAGE_WIDTH) - 4.0) / scale).floor() - 2.0 * MAX_TOP_FILLET_RADIUS;
    widest.max(MAX_ADJUSTED_COLLAPSED_WIDTH)
}

pub fn max_expanded_width(scale: f64, room_width: f64) -> f64 {
    max_collapsed_width(scale, room_width).max(EXPANDED_WIDTH)
}

pub fn max_expanded_height(scale: f64, room_height: f64) -> f64 {
    ((room_height - STAGE_PADDING_Y) / scale)
        .floor()
        .max(DEFAULT_EXPANDED_HEIGHT + EXPANDED_HEIGHT_RANGE)
}

pub fn stage_room(screen: Option<&Screen>) -> (f64, f64) {
    let Some(screen) = screen else {
        return (
            STAGE_WIDTH,
            DEFAULT_EXPANDED_HEIGHT + EXPANDED_HEIGHT_RANGE + STAGE_PADDING_Y,
        );
    };
    let scale = screen.scale.max(0.1);
    (
        f64::from(screen.work.width) / scale,
        f64::from(screen.work.height) / scale,
    )
}

pub fn stage_shrink_delay(motion_speed: f64) -> Duration {
    let speed = if motion_speed.is_finite() {
        motion_speed.clamp(MIN_MOTION_SPEED, MAX_MOTION_SPEED)
    } else {
        1.0
    };
    Duration::from_millis((STAGE_SHRINK_DELAY_MS / speed).ceil() as u64)
}

pub fn stage_width_for(stage: &Stage) -> f64 {
    let need =
        |width: f64, scale: f64| ((width + 2.0 * MAX_TOP_FILLET_RADIUS) * scale + 4.0).ceil();
    let mut needed = need(stage.base_size().0, stage.active_scale());
    if stage.side().is_none() {
        needed = needed
            .max(need(stage.collapsed_width, stage.collapsed_scale))
            .max(need(stage.widest_panel(), stage.expanded_scale));
    }
    if needed.is_finite() {
        STAGE_WIDTH.max(needed)
    } else {
        STAGE_WIDTH
    }
}

fn can_shrink_tucked_stage(stage: &Stage) -> bool {
    stage.mode == Mode::Collapsed
        && stage.tucked
        && !stage.popups.need_room()
        && stage.side().is_none()
        && !stage.is_anchored_below()
        && !stage.dragging
        && stage.resize_reach.1 <= 0.0
}

pub fn stage_height_for(stage: &Stage) -> f64 {
    if can_shrink_tucked_stage(stage) {
        let collapsed = (stage.collapsed_height * stage.collapsed_scale).ceil();
        return (collapsed + TUCKED_STAGE_PAD).clamp(TUCKED_STAGE_MIN_HEIGHT, STAGE_HEIGHT);
    }
    let side_column = if stage.side().is_some() {
        (stage.side_column_height * stage.collapsed_scale).ceil() + STAGE_PADDING_Y
    } else {
        0.0
    };
    let placed = stage.placed_position();
    let free_floating = !stage.tucked
        && stage.attached_edge.is_none()
        && !placed.is_some_and(|position| position.is_bottom())
        && (placed.is_some() || stage.margin_y > 0.0);
    let expanded = if stage.mode == Mode::Expanded || stage.resize_reach.1 > 0.0 || free_floating {
        (stage.expanded_height.max(stage.resize_reach.1) * stage.expanded_scale).ceil()
            + STAGE_PADDING_Y
    } else {
        0.0
    };
    STAGE_HEIGHT.max(expanded).max(side_column) + taskbar::panel_room(stage)
}

pub fn stage_size_for(stage: &Stage) -> (f64, f64) {
    (stage_width_for(stage), stage_height_for(stage))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ResizeStep {
    pub now: (f64, f64),
    pub later: Option<Duration>,
}

pub fn resize_step(
    current: (f64, f64),
    target: (f64, f64),
    anchored_below: bool,
    shrink_delay: Duration,
) -> ResizeStep {
    if anchored_below || (target.0 >= current.0 && target.1 >= current.1) {
        return ResizeStep {
            now: target,
            later: None,
        };
    }
    ResizeStep {
        now: (current.0.max(target.0), current.1.max(target.1)),
        later: Some(shrink_delay),
    }
}
