use super::fit::StageAlign;
use super::hit::Popups;
use super::notch::{Notch, SIMULATED_NOTCH_TUCKED_VISIBLE};
use super::screens::AbsentPosition;
use super::size::{
    COLLAPSED_HEIGHT, COLLAPSED_WIDTH, DEFAULT_COLLAPSED_SCALE, DEFAULT_EXPANDED_HEIGHT,
    DEFAULT_EXPANDED_SCALE, EXPANDED_RADIUS, EXPANDED_WIDTH, MIN_PREVIEW_WIDTH, PREVIEW_HEIGHT,
    SIDE_COLUMN_MIN_HEIGHT, STAGE_WIDTH, TUCKED_EDGE_HEIGHT, TUCKED_LINE_HEIGHT, stage_size_for,
};
use super::taskbar::Taskbar;
use super::types::{CornerShape, Edge, Mode, MonitorFollow, Position, TuckStyle};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stage {
    pub mode: Mode,
    pub tucked: bool,
    pub dimmed: bool,
    pub game_passthrough: bool,
    pub dragging: bool,
    pub out_at_top: bool,
    pub tuck_style: TuckStyle,
    pub tuck_lip_height: Option<f64>,
    pub tuck_lip_width: Option<f64>,
    pub collapsed_scale: f64,
    pub expanded_scale: f64,
    pub collapsed_width: f64,
    pub collapsed_height: f64,
    pub preview_width: f64,
    pub preview_height: f64,
    pub expanded_width: f64,
    pub widest_width: f64,
    pub expanded_height: f64,
    pub side_column_height: f64,
    pub resize_reach: (f64, f64),
    pub corner_radius: f64,
    pub corner_shape: CornerShape,
    pub motion_speed: f64,
    pub margin_y: f64,
    pub under_menu_bar: bool,
    pub fit_notch: bool,
    pub auto_form: bool,
    pub notch_drop: bool,
    pub notch_ring_extra: f64,
    pub snaps_home: bool,
    pub only_top: bool,
    pub monitor_follow: MonitorFollow,
    pub followed_monitor: Option<(i32, i32)>,
    pub position: Option<Position>,
    pub position_restored: bool,
    pub popups: Popups,
    pub taskbar: Taskbar,
    pub absent: Option<AbsentPosition>,
    pub attached_edge: Option<Edge>,
    pub notch: Option<Notch>,
    pub top_tuck_clipped: bool,
    pub bottom_tuck_clipped: bool,
    pub stage_width: f64,
    pub work_room: Option<(f64, f64)>,
    pub align: StageAlign,
    pub drag_shift: (i32, i32),
}

impl Default for Stage {
    fn default() -> Self {
        Self {
            mode: Mode::Collapsed,
            tucked: false,
            dimmed: false,
            game_passthrough: false,
            dragging: false,
            out_at_top: false,
            tuck_style: TuckStyle::Edge,
            tuck_lip_height: None,
            tuck_lip_width: None,
            collapsed_scale: DEFAULT_COLLAPSED_SCALE,
            expanded_scale: DEFAULT_EXPANDED_SCALE,
            collapsed_width: COLLAPSED_WIDTH,
            collapsed_height: COLLAPSED_HEIGHT,
            preview_width: MIN_PREVIEW_WIDTH,
            preview_height: PREVIEW_HEIGHT,
            expanded_width: EXPANDED_WIDTH,
            widest_width: 0.0,
            expanded_height: DEFAULT_EXPANDED_HEIGHT,
            side_column_height: SIDE_COLUMN_MIN_HEIGHT,
            resize_reach: (0.0, 0.0),
            corner_radius: EXPANDED_RADIUS,
            corner_shape: CornerShape::Squircle,
            motion_speed: 1.0,
            margin_y: 0.0,
            under_menu_bar: true,
            fit_notch: false,
            auto_form: false,
            notch_drop: false,
            notch_ring_extra: 0.0,
            snaps_home: false,
            only_top: false,
            monitor_follow: MonitorFollow::Primary,
            followed_monitor: None,
            position: None,
            position_restored: false,
            popups: Popups::default(),
            taskbar: Taskbar::default(),
            absent: None,
            attached_edge: Some(Edge::Top),
            notch: None,
            top_tuck_clipped: false,
            bottom_tuck_clipped: false,
            stage_width: 0.0,
            work_room: None,
            align: StageAlign::default(),
            drag_shift: (0, 0),
        }
    }
}

impl TuckStyle {
    pub(crate) fn visible_height(self, lip: Option<f64>) -> Option<f64> {
        match self {
            Self::Edge => Some(lip.unwrap_or(TUCKED_EDGE_HEIGHT)),
            Self::Line => Some(lip.unwrap_or(TUCKED_LINE_HEIGHT)),
            Self::Hidden => None,
        }
    }
}

impl Stage {
    pub fn is_collapsed(&self) -> bool {
        self.mode == Mode::Collapsed
    }

    pub fn is_expanded(&self) -> bool {
        self.mode == Mode::Expanded
    }

    pub fn placed_position(&self) -> Option<Position> {
        self.position
            .filter(|position| self.absent.is_none_or(|absent| !absent.is(*position)))
    }

    pub fn should_restore_position(&self) -> bool {
        !self.position_restored && self.position.is_none()
    }

    pub fn restored_position(&self, saved: Option<Position>) -> Option<Position> {
        if self.should_restore_position() {
            saved
        } else {
            self.position
        }
    }

    pub fn side(&self) -> Option<Edge> {
        self.attached_edge.filter(|edge| edge.is_side())
    }

    pub(crate) fn is_side_column(&self) -> bool {
        self.side().is_some() && self.is_collapsed()
    }

    pub(crate) fn is_side_handle(&self) -> bool {
        self.is_side_column() && self.tucked
    }

    pub fn is_anchored_below(&self) -> bool {
        self.attached_edge == Some(Edge::Bottom)
            || self.placed_position().is_some_and(Position::is_bottom)
    }

    pub fn wants_taskbar(&self) -> bool {
        self.taskbar.supported
            && self
                .placed_position()
                .is_some_and(|position| position.taskbar && position.is_bottom())
    }

    pub fn window_width(&self) -> f64 {
        if self.stage_width > 0.0 {
            self.stage_width
        } else {
            STAGE_WIDTH
        }
    }

    pub(crate) fn widest_panel(&self) -> f64 {
        self.expanded_width
            .max(self.widest_width)
            .max(self.resize_reach.0)
    }

    pub fn active_scale(&self) -> f64 {
        match self.mode {
            Mode::Collapsed | Mode::Preview => self.collapsed_scale,
            Mode::Expanded => self.expanded_scale,
        }
    }

    pub fn dimmed_passthrough(&self) -> bool {
        self.dimmed && self.is_collapsed() && !self.tucked && !self.dragging
    }

    pub fn game_strip_passthrough(&self) -> bool {
        self.game_passthrough && self.tucked && self.is_collapsed() && !self.dragging
    }

    pub fn pointer_passthrough(&self) -> bool {
        self.dimmed_passthrough() || self.game_strip_passthrough()
    }

    fn tuck_visible_height(&self) -> f64 {
        self.tuck_style
            .visible_height(self.tuck_lip_height)
            .unwrap_or(0.0)
    }

    fn top_tuck_clipped_height(&self) -> Option<f64> {
        let clipped = self.top_tuck_clipped
            && self.tucked
            && self.is_collapsed()
            && self.side().is_none()
            && self.attached_edge != Some(Edge::Bottom);
        if !clipped {
            return None;
        }
        match self.notch {
            Some(notch) if notch.slides_to_tuck() => Some(SIMULATED_NOTCH_TUCKED_VISIBLE),
            Some(_) => None,
            None => Some(self.tuck_visible_height()),
        }
    }

    fn bottom_tuck_clipped_height(&self) -> Option<f64> {
        let clipped = self.bottom_tuck_clipped
            && self.tucked
            && self.is_collapsed()
            && self.attached_edge == Some(Edge::Bottom);
        clipped.then(|| self.tuck_visible_height())
    }

    pub(crate) fn tuck_clipped_height(&self) -> Option<f64> {
        self.top_tuck_clipped_height()
            .or_else(|| self.bottom_tuck_clipped_height())
    }

    pub fn docked_at(&self, position: Position) -> Self {
        Self {
            position: Some(position),
            out_at_top: false,
            position_restored: true,
            ..*self
        }
    }

    pub fn sent_home(&self) -> Self {
        Self {
            position: None,
            out_at_top: false,
            dragging: false,
            position_restored: true,
            attached_edge: (self.margin_y <= 0.0).then_some(Edge::Top),
            bottom_tuck_clipped: false,
            ..*self
        }
    }
}

pub fn out_at_top_after(previous: &Stage, tucked: bool, mode: Mode) -> bool {
    if tucked {
        false
    } else if previous.tucked {
        true
    } else {
        previous.out_at_top && !(previous.is_expanded() && mode == Mode::Collapsed)
    }
}

fn side_height_key(stage: &Stage) -> Option<(Edge, u64)> {
    let edge = stage
        .placed_position()
        .and_then(Position::side)
        .map(|(edge, _)| edge)
        .or_else(|| stage.side())?;
    let sided = Stage {
        attached_edge: Some(edge),
        ..*stage
    };
    Some((edge, (sided.base_size().1 * sided.active_scale()).to_bits()))
}

fn panel_reach(stage: &Stage) -> (u64, u64) {
    (
        (stage.expanded_width.max(stage.widest_width) * stage.expanded_scale).to_bits(),
        (stage.expanded_height * stage.expanded_scale).to_bits(),
    )
}

fn bar_size(stage: &Stage) -> (u64, u64) {
    (
        stage.collapsed_width.to_bits(),
        stage.collapsed_height.to_bits(),
    )
}

fn placement_key(stage: &Stage) -> impl PartialEq {
    let (width, height) = stage_size_for(stage);
    (
        (width.to_bits(), height.to_bits(), side_height_key(stage)),
        (
            stage.tucked,
            stage.tuck_style,
            stage.tuck_lip_height.map(f64::to_bits),
            stage.collapsed_scale.to_bits(),
        ),
        (
            stage.margin_y.to_bits(),
            stage.under_menu_bar,
            stage.fit_notch,
            stage.auto_form,
        ),
        (
            stage.position,
            stage.out_at_top,
            stage.dragging,
            stage.attached_edge,
        ),
        (stage.monitor_follow, stage.followed_monitor),
    )
}

pub fn placement_inputs_changed(previous: &Stage, next: &Stage) -> bool {
    let leaves_room = |stage: &Stage| stage.position.is_some() || stage.margin_y > 0.0;
    placement_key(previous) != placement_key(next)
        || (next.wants_taskbar() && bar_size(previous) != bar_size(next))
        || ((leaves_room(previous) || leaves_room(next))
            && panel_reach(previous) != panel_reach(next))
}

pub fn should_place(previous: &Stage, next: &Stage, placed_before: bool) -> bool {
    !placed_before || placement_inputs_changed(previous, next)
}
