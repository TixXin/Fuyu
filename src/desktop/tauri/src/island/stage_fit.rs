use serde::Serialize;
use tauri::{Emitter, Monitor, WebviewWindow};

use super::bottom_edge;
use super::geometry::{
    apply_stage_geometry, island_left_in_stage, island_top_in_stage, monitor_at,
    monitor_for_island_position, nominal_position, resolve_stage_position, shown_custom_position,
    stage_width, tucked_top_offset,
};
#[cfg(test)]
use super::geometry::{island_rect, IslandOnScreen};
use super::notch::{self, Notch};
#[cfg(windows)]
use super::position_guard;
use super::screen;
use super::side::{self, Rect};
use super::state::{
    mutate_window_state, read_window_state, window_state, Edge, IslandMode, IslandPosition,
    IslandWindowState, MonitorFollow,
};
use super::top_edge;
use std::sync::PoisonError;

pub(crate) const STAGE_ALIGN_CHANGED_EVENT: &str = "island-stage-align-changed";

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct IslandStageAlign {
    pub anchor_x: f64,
    pub anchor_y: f64,
    pub work_left: f64,
    pub work_top: f64,
    pub work_width: f64,
    pub work_height: f64,
    pub clamp_x: bool,
    pub clamp_y: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ScreenPlacementInput {
    pub monitor_origin: (i32, i32),
    pub monitor_size: (u32, u32),
    pub work: Rect,
    pub scale: f64,
    pub under_menu_bar: bool,
    pub notch: Option<Notch>,
    pub top_is_outer: bool,
    pub bottom_is_outer: bool,
    pub centered_x: i32,
    pub stage_logical_size: (f64, f64),
    pub on_taskbar: Option<(i32, i32)>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct StagePlacement {
    pub position: (i32, i32),
    pub stage_size: (i32, i32),
    pub stage_logical_width: f64,
    pub attached_edge: Option<Edge>,
    pub top_tuck_clipped: bool,
    pub bottom_tuck_clipped: bool,
    pub work_room: Option<(f64, f64)>,
    pub align: IslandStageAlign,
    pub drag_shift: (i32, i32),
}

impl StagePlacement {
    #[cfg(test)]
    pub(super) fn positioned_state(self, state: IslandWindowState, notch: Option<Notch>) -> IslandWindowState {
        IslandWindowState {
            attached_edge: self.attached_edge,
            notch,
            top_tuck_clipped: self.top_tuck_clipped,
            bottom_tuck_clipped: self.bottom_tuck_clipped,
            stage_logical_width: self.stage_logical_width,
            work_room: self.work_room,
            stage_align: self.align,
            stage_shift: self.drag_shift,
            ..state
        }
    }

    #[cfg(test)]
    pub(super) fn island_on_screen(self, state: IslandWindowState, notch: Option<Notch>) -> IslandOnScreen {
        let positioned = self.positioned_state(state, notch);
        island_rect(
            f64::from(self.position.0),
            f64::from(self.position.1),
            f64::from(self.stage_size.0),
            f64::from(self.stage_size.1),
            positioned,
        )
    }
}

#[tauri::command]
pub fn get_island_stage_align() -> IslandStageAlign {
    read_window_state().stage_align
}

pub(super) fn clamp_span(ideal_left: f64, span: f64, min_edge: f64, max_edge: f64) -> f64 {
    let room = (max_edge - min_edge).max(0.0);
    if span >= room {
        min_edge
    } else {
        ideal_left.clamp(min_edge, max_edge - span)
    }
}

pub(super) fn shell_left_in_stage(
    state: IslandWindowState,
    window_width: f64,
    island_width: f64,
    physical_scale: f64,
) -> f64 {
    if state.side().is_some() {
        return island_left_in_stage(state.side(), window_width, island_width);
    }
    let align = state.stage_align;
    let ideal = (window_width - island_width) / 2.0 + align.anchor_x * physical_scale;
    if align.clamp_x && align.work_width > 0.0 {
        let min_left = align.work_left * physical_scale;
        let max_right = (align.work_left + align.work_width) * physical_scale;
        clamp_span(ideal, island_width, min_left, max_right)
    } else {
        ideal
    }
}

pub(super) fn shell_top_in_stage(
    state: IslandWindowState,
    window_height: f64,
    island_height: f64,
    physical_scale: f64,
) -> f64 {
    if state.attached_edge == Some(Edge::Bottom) {
        return island_top_in_stage(state.attached_edge, window_height, island_height);
    }
    let align = state.stage_align;
    let ideal = align.anchor_y * physical_scale;
    if align.clamp_y && align.work_height > 0.0 {
        let min_top = align.work_top * physical_scale;
        let max_bottom = (align.work_top + align.work_height) * physical_scale;
        clamp_span(ideal, island_height, min_top, max_bottom)
    } else {
        ideal
    }
}

fn begin_drag_align(
    state: IslandWindowState,
    window_size: Option<(f64, f64)>,
) -> (IslandStageAlign, (i32, i32)) {
    if state.side().is_some() {
        return (IslandStageAlign::default(), (0, 0));
    }
    let stage_lw = state.effective_stage_width().max(1.0);
    let (win_w, win_h) = window_size.unwrap_or((stage_lw, super::geometry::STAGE_WINDOW_HEIGHT));
    let physical_scale = (win_w / stage_lw).max(0.1);
    let (base_w, base_h) = state.base_size();
    let island_w = base_w * state.active_scale() * physical_scale;
    let island_h = base_h * state.active_scale() * physical_scale;
    let left = shell_left_in_stage(state, win_w, island_w, physical_scale);
    let offset_x_phys = left + island_w / 2.0 - win_w / 2.0;
    let offset_y_phys = if state.attached_edge == Some(Edge::Bottom) {
        0.0
    } else {
        shell_top_in_stage(state, win_h, island_h, physical_scale)
    };
    let align = IslandStageAlign {
        anchor_x: offset_x_phys / physical_scale,
        anchor_y: offset_y_phys / physical_scale,
        work_left: state.stage_align.work_left,
        work_top: state.stage_align.work_top,
        work_width: state.stage_align.work_width,
        work_height: state.stage_align.work_height,
        clamp_x: false,
        clamp_y: false,
    };
    let shift = (offset_x_phys.round() as i32, offset_y_phys.round() as i32);
    (align, shift)
}

pub(super) fn enter_drag(window: &WebviewWindow, current_state: IslandWindowState) -> Result<(), String> {
    let position = screen::window_position(window)?;
    let win_size = screen::window_size(window).ok().map(|size| (f64::from(size.width), f64::from(size.height)));
    let (drag_align, drag_shift) = begin_drag_align(current_state, win_size);
    mutate_window_state(|state| {
        state.stage_align = drag_align;
        state.stage_shift = drag_shift;
        state.custom_position = Some(IslandPosition::at(position.x + drag_shift.0, position.y + drag_shift.1));
        state.out_at_top = false;
        state.is_dragging = true;
        state.is_dimmed = false;
        *state
    });
    if drag_align != current_state.stage_align {
        let _ = window.emit(STAGE_ALIGN_CHANGED_EVENT, drag_align);
    }
    Ok(())
}

pub(super) fn abort_drag(window: &WebviewWindow, current_state: IslandWindowState) {
    let previous = read_window_state().stage_align;
    mutate_window_state(|state| {
        state.is_dragging = false;
        state.custom_position = current_state.custom_position;
        state.stage_align = current_state.stage_align;
        state.stage_shift = current_state.stage_shift;
        *state
    });
    if previous != current_state.stage_align {
        let _ = window.emit(STAGE_ALIGN_CHANGED_EVENT, current_state.stage_align);
    }
}

pub(super) fn settle_drag_drop(
    window: &WebviewWindow,
    dropped: Option<IslandPosition>,
    previous_edge: Option<Edge>,
    position_changed_event: &str,
) {
    let pre_drop = read_window_state();
    let drag_shift = pre_drop.stage_shift;
    let unshifted_state = IslandWindowState {
        stage_align: IslandStageAlign::default(),
        stage_shift: (0, 0),
        ..pre_drop
    };
    let final_position = dropped.or_else(|| {
        screen::window_position(window).ok().map(|position| {
            side::snap_after_drag(
                window,
                IslandPosition::at(position.x + drag_shift.0, position.y + drag_shift.1),
                unshifted_state,
            )
        })
    });
    let did_finish_drag = {
        let mut state = window_state().lock().unwrap_or_else(PoisonError::into_inner);
        if !state.is_dragging {
            false
        } else {
            state.is_dragging = false;
            state.stage_shift = (0, 0);
            if let Some(position) = final_position {
                state.custom_position = Some(position);
                #[cfg(windows)]
                position_guard::record_intended(tauri::PhysicalPosition::new(position.x, position.y));
            }
            true
        }
    };
    super::focus::set_click_activation(window, matches!(read_window_state().mode, IslandMode::Expanded));
    if !did_finish_drag {
        return;
    }
    if let Some(position) = final_position {
        let _ = window.emit(position_changed_event, nominal_position(window, position));
    }
    let settled = read_window_state();
    let attached_bottom = settled.attached_edge == Some(Edge::Bottom);
    let edge_changed = settled.attached_edge != previous_edge;
    let had_offset = drag_shift != (0, 0) || pre_drop.stage_align != IslandStageAlign::default();
    if dropped.is_some()
        || attached_bottom
        || edge_changed
        || had_offset
        || settled.custom_position.is_some()
        || notch::stale_after_drop(settled)
    {
        if let Err(error) = apply_stage_geometry(window, settled, dropped.is_some()) {
            eprintln!("Failed to settle the island after a drag: {error}");
        }
    }
}

fn select_monitor(window: &WebviewWindow, state: IslandWindowState) -> Result<(Monitor, bool), String> {
    let current_monitor = window.current_monitor().map_err(|error| error.to_string())?;
    let primary_monitor = window.primary_monitor().map_err(|error| error.to_string())?;
    let custom_monitor = state
        .custom_position
        .and_then(|position| monitor_for_island_position(window, position).ok().flatten());
    let has_custom_monitor = custom_monitor.is_some();
    let followed_monitor = match state.monitor_follow {
        MonitorFollow::Primary => None,
        _ => state.followed_monitor.and_then(|point| monitor_at(window, point).ok().flatten()),
    };
    let monitor = custom_monitor
        .or(followed_monitor)
        .or_else(|| primary_monitor.or(current_monitor))
        .ok_or_else(|| "No monitor is available for island positioning.".to_string())?;
    Ok((monitor, has_custom_monitor))
}

pub(super) fn state_on_monitor(state: IslandWindowState, has_custom_monitor: bool) -> IslandWindowState {
    if has_custom_monitor || state.custom_position.is_none() {
        return state;
    }
    IslandWindowState { custom_position: None, attached_edge: None, ..state }
}

pub(super) fn place_window_stage(
    window: &WebviewWindow,
    state: IslandWindowState,
    stage_height: f64,
) -> Result<StagePlacement, String> {
    let (monitor, has_custom_monitor) = select_monitor(window, state)?;
    let state = notch::resolve(window, &monitor, state_on_monitor(state, has_custom_monitor));
    let scale = screen::monitor_scale(&monitor);
    let monitor_position = screen::monitor_origin(&monitor);
    let monitor_size = screen::monitor_size(&monitor);
    let stage_w = stage_width();
    let physical_width = (stage_w * scale).round() as i32;
    let under_menu_bar = notch::under_menu_bar(window, &monitor, state);
    let top_inset = top_edge::top_edge(&monitor, under_menu_bar).y - monitor_position.y;
    let centered_x = crate::dev_lane::stage_x(
        (monitor_position.x, monitor_position.y + top_inset, monitor_size.width as i32),
        (physical_width, (stage_height * scale).round() as i32),
        scale,
    );
    let settled_notch = notch::settle(window, &monitor, state);
    let top_is_outer = top_edge::is_outer_monitor(window, &monitor);
    top_edge::set_tuck_clipped(window, !top_is_outer);
    let bottom_is_outer = bottom_edge::is_outer_monitor(window, &monitor);
    let mut positioned_state = state;
    positioned_state.notch = settled_notch;
    positioned_state.top_tuck_clipped = !top_is_outer;
    let stage_size = (physical_width, (stage_height * scale).round() as i32);
    let on_taskbar = super::taskbar::stage_position(window, &monitor, positioned_state, stage_size);
    let placement = place_stage(
        positioned_state,
        ScreenPlacementInput {
            monitor_origin: (monitor_position.x, monitor_position.y),
            monitor_size: (monitor_size.width, monitor_size.height),
            work: screen::monitor_work_rect(&monitor),
            scale,
            under_menu_bar,
            notch: settled_notch,
            top_is_outer,
            bottom_is_outer,
            centered_x,
            stage_logical_size: (stage_w, stage_height),
            on_taskbar,
        },
    );
    bottom_edge::set_tuck_clipped(window, placement.bottom_tuck_clipped);
    super::edge::set_attached(window, placement.attached_edge);
    sync_stage_align(window, placement);
    Ok(placement)
}

pub(super) fn sync_stage_align(window: &WebviewWindow, placement: StagePlacement) {
    let mut previous_align = IslandStageAlign::default();
    let mut previous_room = None;
    mutate_window_state(|state| {
        previous_align = state.stage_align;
        previous_room = state.work_room;
        state.stage_logical_width = placement.stage_logical_width;
        state.work_room = placement.work_room;
        state.stage_align = placement.align;
        state.stage_shift = placement.drag_shift;
        *state
    });
    if previous_align != placement.align || previous_room != placement.work_room {
        super::glass::refresh_glass(window);
    }
    if previous_align != placement.align {
        let _ = window.emit(STAGE_ALIGN_CHANGED_EVENT, placement.align);
    }
}

fn fit_horizontal(
    state: IslandWindowState,
    attached_edge: Option<Edge>,
    nominal_x: i32,
    stage_pw: i32,
    css_scale: f64,
    work: Rect,
) -> (i32, f64, i32) {
    let work_l = f64::from(work.0);
    let work_w = f64::from(work.2).max(1.0);
    let work_r = work_l + work_w;
    let collapsed_state = IslandWindowState {
        mode: IslandMode::Collapsed,
        attached_edge,
        ..state
    };
    let collapsed_pw = (collapsed_state.base_size().0 * collapsed_state.collapsed_scale * css_scale).min(work_w);
    let preview_pw = (state.preview_width * state.collapsed_scale * css_scale)
        .min(f64::from(stage_pw))
        .min(work_w);
    let widest_base = state.expanded_width.max(state.widest_width).max(state.resize_reach.0);
    let expanded_pw = (widest_base * state.expanded_scale * css_scale).min(work_w);
    let envelope_pw = collapsed_pw.max(preview_pw).max(expanded_pw).min(work_w);
    let half_stage = f64::from(stage_pw) / 2.0;
    let anchor_cx = f64::from(nominal_x) + half_stage;
    if anchor_cx - envelope_pw / 2.0 >= work_l && anchor_cx + envelope_pw / 2.0 <= work_r {
        return (nominal_x, 0.0, 0);
    }
    let env_left = clamp_span(anchor_cx - envelope_pw / 2.0, envelope_pw, work_l, work_r);
    let env_cx = env_left + envelope_pw / 2.0;
    let stage_x = (env_cx - half_stage).round() as i32;
    let stage_cx = f64::from(stage_x) + half_stage;
    let anchor_x = (anchor_cx - stage_cx) / css_scale;
    (stage_x, anchor_x, nominal_x - stage_x)
}

fn fit_vertical(
    state: IslandWindowState,
    nominal_y: i32,
    css_scale: f64,
    work: Rect,
) -> (i32, f64, i32) {
    let work_t = f64::from(work.1);
    let work_h = f64::from(work.3).max(1.0);
    let work_b = work_t + work_h;
    let collapsed_ph = (state.collapsed_height * state.collapsed_scale * css_scale).min(work_h);
    let preview_ph = (state.preview_height * state.collapsed_scale * css_scale).min(work_h);
    let expanded_ph = (state.expanded_height.max(state.resize_reach.1) * state.expanded_scale * css_scale).min(work_h);
    let envelope_ph = collapsed_ph.max(preview_ph).max(expanded_ph).min(work_h);
    if f64::from(nominal_y) >= work_t && f64::from(nominal_y) + envelope_ph <= work_b {
        return (nominal_y, 0.0, 0);
    }
    let env_top = clamp_span(f64::from(nominal_y), envelope_ph, work_t, work_b);
    let stage_y = env_top.round() as i32;
    let anchor_y = f64::from(nominal_y - stage_y) / css_scale;
    (stage_y, anchor_y, nominal_y - stage_y)
}

pub(super) fn place_stage(state: IslandWindowState, screen: ScreenPlacementInput) -> StagePlacement {
    let scale = screen.scale.max(0.1);
    let stage_lw = screen.stage_logical_size.0.max(1.0);
    let stage_lh = screen.stage_logical_size.1.max(1.0);
    let stage_pw = (stage_lw * scale).round() as i32;
    let stage_ph = (stage_lh * scale).round() as i32;
    let stage_size = (stage_pw, stage_ph);
    let css_scale = if stage_pw > 0 { f64::from(stage_pw) / stage_lw } else { scale };
    let work_w_css = f64::from(screen.work.2).max(1.0) / css_scale;
    let work_h_css = f64::from(screen.work.3).max(1.0) / css_scale;
    let work_room = Some((work_w_css, work_h_css));

    let physical_top_offset = (state.margin_y * scale).round() as i32;
    let tucked_offset = tucked_top_offset(state.collapsed_scale, scale, state.tuck_style, state.tuck_lip_height);
    let top_inset = top_edge::top_edge_at(screen.monitor_origin.1, screen.work.1, screen.under_menu_bar).y - screen.monitor_origin.1;
    let normal_y = screen.monitor_origin.1 + top_inset + physical_top_offset;
    let tucked_y = top_edge::tuck_y(
        screen.monitor_origin.1,
        top_inset,
        normal_y,
        tucked_offset,
        screen.notch,
        scale,
        screen.top_is_outer,
    );
    let top_tuck_clipped = !screen.top_is_outer;
    let mut positioned = state;
    positioned.notch = screen.notch;
    positioned.top_tuck_clipped = top_tuck_clipped;
    positioned.stage_logical_width = stage_lw;
    positioned.work_room = work_room;

    let side = positioned.custom_position.and_then(side::stored_side);
    let bottom = positioned.custom_position.filter(|pos| bottom_edge::is_bottom(*pos));
    let bottom_tuck_clipped = bottom.is_some() && screen.on_taskbar.is_none() && !screen.bottom_is_outer;
    positioned.bottom_tuck_clipped = bottom_tuck_clipped;

    let (position, attached_edge, anchor_x, anchor_y, clamp_x, clamp_y, drag_shift) = match (side, bottom) {
        (Some((edge, along)), _) => {
            let mut sided = positioned;
            sided.attached_edge = Some(edge);
            let pos = side::stage_position(edge, along, screen.work, stage_pw, side::island_height(sided, css_scale));
            (pos, Some(edge), 0.0, 0.0, false, false, (0, 0))
        }
        (_, Some(pos)) => {
            let tuck_depth = bottom_edge::tuck_depth(state.is_tucked, tucked_offset, screen.bottom_is_outer);
            if let Some(taskbar_pos) = screen.on_taskbar {
                (taskbar_pos, Some(Edge::Bottom), 0.0, 0.0, false, false, (0, 0))
            } else {
                let (stage_x, ax, shift_x) = fit_horizontal(positioned, Some(Edge::Bottom), pos.x, stage_pw, css_scale, screen.work);
                let stage_y = bottom_edge::stage_y(screen.work, stage_ph, tuck_depth);
                ((stage_x, stage_y), Some(Edge::Bottom), ax, 0.0, true, false, (shift_x, 0))
            }
        }
        _ => {
            positioned.custom_position = shown_custom_position(positioned, normal_y);
            let top_y = screen.monitor_origin.1 + top_inset;
            let attached = top_edge::is_top_attached(positioned.custom_position, positioned.margin_y, top_y)
                .then_some(Edge::Top);
            let nominal = resolve_stage_position(positioned, screen.centered_x, normal_y, tucked_y);
            let (stage_x, ax, shift_x) = fit_horizontal(positioned, attached, nominal.0, stage_pw, css_scale, screen.work);
            if attached == Some(Edge::Top) || state.is_tucked {
                ((stage_x, nominal.1), attached, ax, 0.0, true, false, (shift_x, 0))
            } else {
                let (stage_y, ay, shift_y) = fit_vertical(positioned, nominal.1, css_scale, screen.work);
                ((stage_x, stage_y), attached, ax, ay, true, true, (shift_x, shift_y))
            }
        }
    };

    let align = IslandStageAlign {
        anchor_x,
        anchor_y,
        work_left: f64::from(screen.work.0 - position.0) / css_scale,
        work_top: f64::from(screen.work.1 - position.1) / css_scale,
        work_width: work_w_css,
        work_height: work_h_css,
        clamp_x,
        clamp_y,
    };

    StagePlacement {
        position,
        stage_size,
        stage_logical_width: stage_lw,
        attached_edge,
        top_tuck_clipped,
        bottom_tuck_clipped,
        work_room,
        align,
        drag_shift,
    }
}
