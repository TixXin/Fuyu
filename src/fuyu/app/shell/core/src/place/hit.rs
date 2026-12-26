use super::fit::{shell_left, shell_top};
use super::size::TUCKED_HOT_ZONE_HEIGHT;
use super::state::Stage;
use super::taskbar;
use super::types::{Area, CornerShape, Edge, TuckStyle};

const WAKE_MARGIN: f64 = 120.0;
pub const DIM_WAKE_MARGIN: f64 = 24.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Popups {
    pub banner: Option<Area>,
    pub side_bubble: Option<Area>,
    pub overflow: Option<Area>,
}

fn usable(area: Option<Area>) -> Option<Area> {
    area.filter(|area| {
        [area.left, area.top, area.width, area.height]
            .iter()
            .all(|value| value.is_finite())
            && area.width > 0.0
            && area.height > 0.0
    })
}

impl Popups {
    pub fn need_room(&self) -> bool {
        usable(self.banner).or(usable(self.overflow)).is_some()
    }

    pub fn hit_area(&self) -> Option<Area> {
        usable(self.side_bubble)
            .or(usable(self.overflow))
            .or(usable(self.banner))
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct RoundedArea {
    pub(crate) area: Area,
    pub(crate) bottom_radius: f64,
    pub(crate) top_radius: f64,
    pub(crate) shape: CornerShape,
}

impl RoundedArea {
    pub(crate) fn contains(&self, (x, y): (f64, f64)) -> bool {
        let Area {
            left,
            top,
            width,
            height,
        } = self.area;
        let (right, bottom) = (self.area.right(), self.area.bottom());
        if !self.area.contains((x, y)) {
            return false;
        }

        let top_radius = self.top_radius.min(width / 2.0).min(height / 2.0);
        if y < top + top_radius && (x < left + top_radius || x > right - top_radius) {
            let center_x = if x < left + top_radius {
                left + top_radius
            } else {
                right - top_radius
            };
            return self
                .shape
                .contains(x - center_x, y - (top + top_radius), top_radius);
        }

        let radius = self.bottom_radius.min(width / 2.0).min(height);
        if y <= bottom - radius || (x >= left + radius && x <= right - radius) {
            return true;
        }
        let center_x = if x < left + radius {
            left + radius
        } else {
            right - radius
        };
        self.shape
            .contains(x - center_x, y - (bottom - radius), radius)
    }
}

pub(crate) fn island_left(side: Option<Edge>, window_width: f64, island_width: f64) -> f64 {
    match side {
        Some(Edge::Left) => 0.0,
        Some(Edge::Right) => window_width - island_width,
        _ => (window_width - island_width) / 2.0,
    }
}

pub(crate) fn island_top(edge: Option<Edge>, window_height: f64, island_height: f64) -> f64 {
    match edge {
        Some(Edge::Bottom) => (window_height - island_height).max(0.0),
        _ => 0.0,
    }
}

fn pixels_per_unit(window: Area, stage: &Stage) -> f64 {
    window.width / stage.window_width()
}

pub fn island_area(window: Area, stage: &Stage) -> Area {
    let scale = pixels_per_unit(window, stage);
    let (base_width, base_height) = stage.base_size();
    let width = base_width * stage.active_scale() * scale;
    let height = stage
        .tuck_clipped_height()
        .map_or(base_height * stage.active_scale() * scale, |clipped| {
            clipped * scale
        });
    Area {
        left: window.left + shell_left(stage, window.width, width, scale),
        top: window.top + shell_top(stage, window.height, height, scale),
        width,
        height,
    }
}

pub fn unclipped_island_area(window: Area, stage: &Stage) -> Area {
    island_area(
        window,
        &Stage {
            top_tuck_clipped: false,
            bottom_tuck_clipped: false,
            ..*stage
        },
    )
}

pub fn shown_area(window: Area, stage: &Stage) -> Area {
    taskbar::panel_area(window, stage).unwrap_or_else(|| island_area(window, stage))
}

pub fn cursor_inside(window: Area, cursor: (f64, f64), stage: &Stage) -> bool {
    taskbar::cursor_on_bar_or_panel(window, cursor, stage)
        .unwrap_or_else(|| cursor_on_island(window, cursor, stage))
}

pub fn cursor_on_island(window: Area, (cursor_x, cursor_y): (f64, f64), stage: &Stage) -> bool {
    let scale = pixels_per_unit(window, stage);
    let (x, y) = (cursor_x - window.left, cursor_y - window.top);
    let (base_width, base_height) = stage.base_size();
    let width = base_width * stage.active_scale() * scale;
    let height = base_height * stage.active_scale() * scale;
    let left = shell_left(stage, window.width, width, scale);
    let top = shell_top(stage, window.height, height, scale);
    let bottom_radius = stage.bottom_corner_radius() * stage.active_scale() * scale;
    let hot_zone = TUCKED_HOT_ZONE_HEIGHT * scale;
    let hides = stage.tuck_style == TuckStyle::Hidden && stage.notch.is_none();

    if let Some(side) = stage.side() {
        let depth = if side == Edge::Right {
            left + width - x
        } else {
            x - left
        };
        if stage.is_side_handle() && hides {
            return depth >= 0.0 && depth <= hot_zone && y >= top && y <= top + height;
        }
        let turned = RoundedArea {
            area: Area::new(top, 0.0, height, width),
            bottom_radius,
            top_radius: 0.0,
            shape: stage.corner_shape,
        };
        return turned.contains((y, depth));
    }

    let at_bottom = stage.attached_edge == Some(Edge::Bottom);
    let clipped = stage.tuck_clipped_height();
    if stage.tucked && hides {
        if x < left || x > left + width {
            return false;
        }
        let hidden_depth = if clipped.is_some() {
            0.0
        } else {
            height.ceil()
        };
        return if at_bottom {
            y >= (window.height - hidden_depth).max(0.0) - hot_zone && y <= window.height
        } else {
            y >= 0.0 && y <= hidden_depth + hot_zone
        };
    }

    let shown = match clipped {
        Some(visible) => {
            let height = visible * scale;
            RoundedArea {
                area: Area::new(
                    left,
                    island_top(stage.attached_edge, window.height, height),
                    width,
                    height,
                ),
                bottom_radius: (stage.bottom_corner_radius() * stage.active_scale()).min(visible)
                    * scale,
                top_radius: 0.0,
                shape: stage.corner_shape,
            }
        }
        None => RoundedArea {
            area: Area::new(left, top, width, height),
            bottom_radius,
            top_radius: if at_bottom {
                0.0
            } else {
                stage.top_corner_radius() * stage.active_scale() * scale
            },
            shape: stage.corner_shape,
        },
    };
    let y = if at_bottom {
        2.0 * shown.area.top + shown.area.height - y
    } else {
        y
    };
    shown.contains((x, y))
}

pub fn cursor_near_island(window: Area, cursor: (f64, f64), stage: &Stage) -> bool {
    if stage.tucked {
        return cursor_on_island(window, cursor, stage);
    }
    island_area(window, stage)
        .grown(DIM_WAKE_MARGIN * pixels_per_unit(window, stage))
        .contains(cursor)
}

pub fn cursor_near_stage(window: Area, cursor: (f64, f64), stage: &Stage) -> bool {
    window
        .grown(WAKE_MARGIN * pixels_per_unit(window, stage).max(1.0))
        .contains(cursor)
}

pub fn stage_point(window: Area, (x, y): (f64, f64), stage: &Stage) -> (f64, f64) {
    let scale = pixels_per_unit(window, stage);
    let round = |value: f64| (value * 10.0).round() / 10.0;
    (
        round((x - window.left) / scale),
        round((y - window.top) / scale),
    )
}

pub fn cursor_on_popup(window: Area, cursor: (f64, f64), stage: &Stage) -> bool {
    stage.is_collapsed()
        && !stage.tucked
        && stage
            .popups
            .hit_area()
            .is_some_and(|area| area.contains(stage_point(window, cursor, stage)))
}
