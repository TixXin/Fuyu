use super::edges::{
    TopTuck, bottom_stage_y, bottom_tuck_depth, is_top_attached, tucked_top_offset,
};
use super::hit::{island_left, island_top};
use super::notch::Notch;
use super::screens::Screen;
use super::side::{island_height, side_origin};
use super::state::Stage;
use super::types::{Edge, Mode, Position, Rect};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct StageAlign {
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub work_left: f64,
    pub work_top: f64,
    pub work_width: f64,
    pub work_height: f64,
    pub clamp_x: bool,
    pub clamp_y: bool,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct FitInput {
    pub(crate) screen: Screen,
    pub(crate) under_menu_bar: bool,
    pub(crate) notch: Option<Notch>,
    pub(crate) top_is_outer: bool,
    pub(crate) bottom_is_outer: bool,
    pub(crate) size: (f64, f64),
    pub(crate) on_taskbar: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StageFit {
    pub(crate) window: Rect,
    pub(crate) stage_width: f64,
    pub(crate) attached_edge: Option<Edge>,
    pub(crate) notch: Option<Notch>,
    pub(crate) top_tuck_clipped: bool,
    pub(crate) bottom_tuck_clipped: bool,
    pub(crate) work_room: (f64, f64),
    pub(crate) align: StageAlign,
    pub(crate) drag_shift: (i32, i32),
}

impl StageFit {
    pub(crate) fn applied_to(&self, stage: &Stage) -> Stage {
        Stage {
            attached_edge: self.attached_edge,
            notch: self.notch,
            top_tuck_clipped: self.top_tuck_clipped,
            bottom_tuck_clipped: self.bottom_tuck_clipped,
            stage_width: self.stage_width,
            work_room: Some(self.work_room),
            align: self.align,
            drag_shift: self.drag_shift,
            ..*stage
        }
    }
}

fn clamp_span(ideal_left: f64, span: f64, min_edge: f64, max_edge: f64) -> f64 {
    let room = (max_edge - min_edge).max(0.0);
    if span >= room {
        min_edge
    } else {
        ideal_left.clamp(min_edge, max_edge - span)
    }
}

pub(crate) fn shell_left(stage: &Stage, window_width: f64, island_width: f64, scale: f64) -> f64 {
    let left = island_left(stage.side(), window_width, island_width);
    if stage.side().is_some() {
        return left;
    }
    let align = stage.align;
    let ideal = left + align.anchor_x * scale;
    if align.clamp_x && align.work_width > 0.0 {
        clamp_span(
            ideal,
            island_width,
            align.work_left * scale,
            (align.work_left + align.work_width) * scale,
        )
    } else {
        ideal
    }
}

pub(crate) fn shell_top(stage: &Stage, window_height: f64, island_height: f64, scale: f64) -> f64 {
    if stage.attached_edge == Some(Edge::Bottom) {
        return island_top(stage.attached_edge, window_height, island_height);
    }
    let align = stage.align;
    let ideal = align.anchor_y * scale;
    if align.clamp_y && align.work_height > 0.0 {
        clamp_span(
            ideal,
            island_height,
            align.work_top * scale,
            (align.work_top + align.work_height) * scale,
        )
    } else {
        ideal
    }
}

pub fn island_spot(stage: &Stage, window: (f64, f64), island: (f64, f64)) -> (f64, f64) {
    (
        shell_left(stage, window.0, island.0, 1.0),
        shell_top(stage, window.1, island.1, 1.0),
    )
}

struct AxisFit {
    stage: i32,
    anchor: f64,
    shift: i32,
}

impl AxisFit {
    fn unmoved(stage: i32) -> Self {
        Self {
            stage,
            anchor: 0.0,
            shift: 0,
        }
    }
}

fn fit_horizontal(
    stage: &Stage,
    attached_edge: Option<Edge>,
    nominal_x: i32,
    stage_px: i32,
    scale: f64,
    work: Rect,
) -> AxisFit {
    let (work_left, work_right) = (
        f64::from(work.left),
        f64::from(work.left) + f64::from(work.width).max(1.0),
    );
    let work_width = work_right - work_left;
    let collapsed = Stage {
        mode: Mode::Collapsed,
        attached_edge,
        ..*stage
    };
    let collapsed_px = collapsed.base_size().0 * stage.collapsed_scale * scale;
    let preview_px = (stage.preview_width * stage.collapsed_scale * scale).min(f64::from(stage_px));
    let expanded_px = stage.widest_panel() * stage.expanded_scale * scale;
    let reach = collapsed_px
        .max(preview_px)
        .max(expanded_px)
        .min(work_width);
    let half_stage = f64::from(stage_px) / 2.0;
    let anchor_center = f64::from(nominal_x) + half_stage;
    if anchor_center - reach / 2.0 >= work_left && anchor_center + reach / 2.0 <= work_right {
        return AxisFit::unmoved(nominal_x);
    }
    let center =
        clamp_span(anchor_center - reach / 2.0, reach, work_left, work_right) + reach / 2.0;
    let stage_x = (center - half_stage).round() as i32;
    let anchor = (anchor_center - (f64::from(stage_x) + half_stage)) / scale;
    AxisFit {
        stage: stage_x,
        anchor,
        shift: nominal_x - stage_x,
    }
}

fn fit_vertical(stage: &Stage, nominal_y: i32, scale: f64, work: Rect) -> AxisFit {
    let (work_top, work_bottom) = (
        f64::from(work.top),
        f64::from(work.top) + f64::from(work.height).max(1.0),
    );
    let collapsed_px = stage.collapsed_height * stage.collapsed_scale * scale;
    let preview_px = stage.preview_height * stage.collapsed_scale * scale;
    let expanded_px =
        stage.expanded_height.max(stage.resize_reach.1) * stage.expanded_scale * scale;
    let reach = collapsed_px
        .max(preview_px)
        .max(expanded_px)
        .min(work_bottom - work_top);
    let nominal = f64::from(nominal_y);
    if nominal >= work_top && nominal + reach <= work_bottom {
        return AxisFit::unmoved(nominal_y);
    }
    let stage_y = clamp_span(nominal, reach, work_top, work_bottom).round() as i32;
    AxisFit {
        stage: stage_y,
        anchor: f64::from(nominal_y - stage_y) / scale,
        shift: nominal_y - stage_y,
    }
}

pub(crate) fn shown_position(stage: &Stage, normal_y: i32) -> Option<Position> {
    stage.placed_position().map(|position| {
        if stage.out_at_top && !stage.tucked {
            Position::at(position.x, position.y.min(normal_y))
        } else {
            position
        }
    })
}

pub(crate) fn resolve_origin(
    stage: &Stage,
    position: Option<Position>,
    centered_x: i32,
    normal_y: i32,
    tucked_y: i32,
) -> (i32, i32) {
    let x = position.map_or(centered_x, |position| position.x);
    let y = if stage.tucked {
        tucked_y
    } else {
        position.map_or(normal_y, |position| position.y)
    };
    (x, y)
}

struct Anchored {
    origin: (i32, i32),
    edge: Option<Edge>,
    anchor: (f64, f64),
    clamp: (bool, bool),
    shift: (i32, i32),
}

impl Anchored {
    fn still(origin: (i32, i32), edge: Edge) -> Self {
        Self {
            origin,
            edge: Some(edge),
            anchor: (0.0, 0.0),
            clamp: (false, false),
            shift: (0, 0),
        }
    }
}

pub(crate) fn fit_stage(stage: &Stage, input: &FitInput) -> StageFit {
    let Screen { frame, work, .. } = input.screen;
    let scale = input.screen.scale.max(0.1);
    let stage_width = input.size.0.max(1.0);
    let stage_px = (stage_width * scale).round() as i32;
    let stage_height_px = (input.size.1.max(1.0) * scale).round() as i32;
    let css_scale = if stage_px > 0 {
        f64::from(stage_px) / stage_width
    } else {
        scale
    };
    let work_room = (
        f64::from(work.width).max(1.0) / css_scale,
        f64::from(work.height).max(1.0) / css_scale,
    );

    let placed = stage.placed_position();
    let bottom = placed.filter(|position| position.is_bottom());
    let bottom_tuck_clipped =
        bottom.is_some() && input.on_taskbar.is_none() && !input.bottom_is_outer;
    let positioned = Stage {
        notch: input.notch,
        top_tuck_clipped: !input.top_is_outer,
        bottom_tuck_clipped,
        stage_width,
        work_room: Some(work_room),
        ..*stage
    };
    let tucked_offset = tucked_top_offset(
        stage.collapsed_scale,
        scale,
        stage.tuck_style,
        stage.tuck_lip_height,
    );

    let anchored = if let Some((edge, along)) = placed.and_then(Position::side) {
        let sided = Stage {
            attached_edge: Some(edge),
            ..positioned
        };
        Anchored::still(
            side_origin(
                edge,
                along,
                work,
                stage_px,
                island_height(&sided, css_scale),
            ),
            edge,
        )
    } else if let Some(position) = bottom {
        match input.on_taskbar {
            Some(origin) => Anchored::still(origin, Edge::Bottom),
            None => {
                let depth = bottom_tuck_depth(stage.tucked, tucked_offset, input.bottom_is_outer);
                let across = fit_horizontal(
                    &positioned,
                    Some(Edge::Bottom),
                    position.x,
                    stage_px,
                    css_scale,
                    work,
                );
                Anchored {
                    origin: (across.stage, bottom_stage_y(work, stage_height_px, depth)),
                    edge: Some(Edge::Bottom),
                    anchor: (across.anchor, 0.0),
                    clamp: (true, false),
                    shift: (across.shift, 0),
                }
            }
        }
    } else {
        let top_y = input.screen.top_edge(input.under_menu_bar).y;
        let normal_y = top_y + (stage.margin_y * scale).round() as i32;
        let tuck = TopTuck {
            edge_y: top_y,
            normal_y,
            offset: tucked_offset,
            notch: input.notch,
            scale,
            is_outer: input.top_is_outer,
        };
        let shown = shown_position(&positioned, normal_y);
        let edge = is_top_attached(shown, stage.margin_y, top_y).then_some(Edge::Top);
        let centered_x = frame.left + (frame.width - stage_px) / 2;
        let nominal = resolve_origin(stage, shown, centered_x, normal_y, tuck.y());
        let across = fit_horizontal(&positioned, edge, nominal.0, stage_px, css_scale, work);
        let free = edge.is_none() && !stage.tucked;
        let down = if free {
            fit_vertical(&positioned, nominal.1, css_scale, work)
        } else {
            AxisFit::unmoved(nominal.1)
        };
        Anchored {
            origin: (across.stage, down.stage),
            edge,
            anchor: (across.anchor, down.anchor),
            clamp: (true, free),
            shift: (across.shift, down.shift),
        }
    };

    let (left, top) = anchored.origin;
    StageFit {
        window: Rect::new(left, top, stage_px, stage_height_px),
        stage_width,
        attached_edge: anchored.edge,
        notch: input.notch,
        top_tuck_clipped: positioned.top_tuck_clipped,
        bottom_tuck_clipped,
        work_room,
        align: StageAlign {
            anchor_x: anchored.anchor.0,
            anchor_y: anchored.anchor.1,
            work_left: f64::from(work.left - left) / css_scale,
            work_top: f64::from(work.top - top) / css_scale,
            work_width: work_room.0,
            work_height: work_room.1,
            clamp_x: anchored.clamp.0,
            clamp_y: anchored.clamp.1,
        },
        drag_shift: anchored.shift,
    }
}
