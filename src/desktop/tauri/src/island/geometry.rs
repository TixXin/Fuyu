use std::{
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};
use tauri::{LogicalSize, Monitor, PhysicalPosition, Size, WebviewWindow};

use super::screen;
use super::state::{
    mutate_window_state, read_window_state, CornerShape, Edge, IslandMode, IslandPosition, IslandWindowState, MonitorFollow,
    TuckStyle,
};

pub(super) const STAGE_WINDOW_WIDTH: f64 = 820.0;
pub(super) const STAGE_WINDOW_HEIGHT: f64 = 460.0;
pub(super) const DEFAULT_MARGIN_Y: f64 = 0.0;
pub(super) const DEFAULT_COLLAPSED_SCALE: f64 = 0.89;
pub(super) const DEFAULT_EXPANDED_SCALE: f64 = 0.91;
pub(super) const MIN_COLLAPSED_ISLAND_WIDTH: f64 = 280.0;
pub(super) const COLLAPSED_ISLAND_WIDTH: f64 = 340.0;
pub(super) const MIN_ADJUSTED_COLLAPSED_WIDTH: f64 = 220.0;
pub(super) const MAX_ADJUSTED_COLLAPSED_WIDTH: f64 = 520.0;
pub(super) const MIN_COLLAPSED_ISLAND_HEIGHT: f64 = 28.0;
pub(super) const COLLAPSED_ISLAND_HEIGHT: f64 = 38.0;
pub(super) const PREVIEW_ISLAND_HEIGHT: f64 = 86.0;
pub(super) const MIN_PREVIEW_ISLAND_WIDTH: f64 = 400.0;
pub(super) const MAX_GROWN_COLLAPSED_HEIGHT: f64 = 140.0;

pub(super) fn grown_collapsed_height(height: f64) -> f64 {
    if height.is_finite() {
        height.clamp(MIN_COLLAPSED_ISLAND_HEIGHT, MAX_GROWN_COLLAPSED_HEIGHT)
    } else {
        COLLAPSED_ISLAND_HEIGHT
    }
}
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) const COLLAPSED_RADIUS: f64 = 22.0;
pub(super) const PREVIEW_RADIUS: f64 = 24.0;
pub(super) const EXPANDED_ISLAND_WIDTH: f64 = 560.0;
pub(super) const SIDE_HANDLE_WIDTH: f64 = 12.0;
pub(super) const SIDE_HANDLE_HEIGHT: f64 = 72.0;
pub(super) const SIDE_HANDLE_RADIUS: f64 = 6.0;
pub(super) const SIDE_COLUMN_WIDTH: f64 = 44.0;
pub(super) const SIDE_COLUMN_MIN_HEIGHT: f64 = 48.0;
pub(super) const SIDE_COLUMN_MAX_HEIGHT: f64 = 1200.0;

const MAX_TOP_FILLET_RADIUS: f64 = 12.0;

pub(super) fn max_expanded_width(scale: f64, room_width: f64) -> f64 {
    max_collapsed_width(scale, room_width).max(EXPANDED_ISLAND_WIDTH)
}

pub(super) fn max_collapsed_width(scale: f64, room_width: f64) -> f64 {
    (((room_width.max(STAGE_WINDOW_WIDTH) - 4.0) / scale).floor() - 2.0 * MAX_TOP_FILLET_RADIUS).max(MAX_ADJUSTED_COLLAPSED_WIDTH)
}

pub(super) fn max_expanded_height(scale: f64, room_height: f64) -> f64 {
    ((room_height - STAGE_WINDOW_PADDING_Y) / scale)
        .floor()
        .max(DEFAULT_EXPANDED_ISLAND_HEIGHT + EXPANDED_ISLAND_HEIGHT_RANGE)
}

pub(super) fn stage_room(window: &WebviewWindow) -> (f64, f64) {
    let Some(monitor) = window.current_monitor().ok().flatten() else {
        return (STAGE_WINDOW_WIDTH, DEFAULT_EXPANDED_ISLAND_HEIGHT + EXPANDED_ISLAND_HEIGHT_RANGE + STAGE_WINDOW_PADDING_Y);
    };
    let scale = screen::monitor_scale(&monitor).max(0.1);
    let (_, _, width, height) = screen::monitor_work_rect(&monitor);
    (f64::from(width) / scale, f64::from(height) / scale)
}

static STAGE_WIDTH_BITS: AtomicU64 = AtomicU64::new(0);

pub(super) fn stage_width() -> f64 {
    let width = f64::from_bits(STAGE_WIDTH_BITS.load(Ordering::SeqCst));
    if width > 0.0 {
        width
    } else {
        STAGE_WINDOW_WIDTH
    }
}

pub(super) fn stage_width_for(state: IslandWindowState) -> f64 {
    let (width, _) = state.base_size();
    let need = |width: f64, scale: f64| ((width + 2.0 * MAX_TOP_FILLET_RADIUS) * scale + 4.0).ceil();
    let mut needed = need(width, state.active_scale());
    if state.side().is_none() {
        needed = needed.max(need(state.expanded_width.max(state.resize_reach.0).max(state.widest_width), state.expanded_scale));
    }
    if needed.is_finite() {
        STAGE_WINDOW_WIDTH.max(needed)
    } else {
        STAGE_WINDOW_WIDTH
    }
}

fn half_stage(width: f64, scale: f64) -> i32 {
    (width * scale / 2.0).round() as i32
}

pub(super) fn shift_custom_position(state: IslandWindowState, shift: i32) -> IslandWindowState {
    let mut shifted = state;
    if shift != 0 {
        shifted.custom_position = state.custom_position.map(|position| shift_position(position, shift));
    }
    shifted
}

fn shift_position(position: IslandPosition, shift: i32) -> IslandPosition {
    if super::side::stored_side(position).is_some() {
        position
    } else {
        IslandPosition { x: position.x + shift, ..position }
    }
}

pub(super) fn nominal_position(window: &WebviewWindow, position: IslandPosition) -> IslandPosition {
    let scale = screen::window_scale(window).unwrap_or(1.0);
    shift_position(position, half_stage(stage_width(), scale) - half_stage(STAGE_WINDOW_WIDTH, scale))
}

fn commit_stage_width(window: &WebviewWindow, width: f64) -> i32 {
    let previous = stage_width();
    STAGE_WIDTH_BITS.store(width.to_bits(), Ordering::SeqCst);
    if previous.to_bits() == width.to_bits() {
        return 0;
    }
    let scale = screen::window_scale(window).unwrap_or(1.0);
    let shift = half_stage(previous, scale) - half_stage(width, scale);
    if shift != 0 {
        mutate_window_state(|state| {
            *state = shift_custom_position(*state, shift);
            *state
        });
    }
    shift
}
pub(super) const DEFAULT_EXPANDED_ISLAND_HEIGHT: f64 = 320.0;
pub(super) const MIN_EXPANDED_ISLAND_HEIGHT: f64 = 72.0;
pub(super) const EXPANDED_ISLAND_HEIGHT_RANGE: f64 = 390.0;
pub(super) const EXPANDED_RADIUS: f64 = 30.0;
pub(super) const MIN_CORNER_RADIUS: f64 = 16.0;
pub(super) const MAX_CORNER_RADIUS: f64 = 40.0;
pub(super) const STAGE_WINDOW_PADDING_Y: f64 = 24.0;
pub(super) const TUCKED_VISIBLE_EDGE_HEIGHT: f64 = 10.0;
pub(super) const TUCKED_VISIBLE_LINE_HEIGHT: f64 = 4.0;
pub(super) const TUCKED_HIDDEN_HOTZONE_HEIGHT: f64 = 2.0;
pub(super) const POSITION_ANIMATION_DURATION: Duration = Duration::from_millis(320);

pub(super) fn tucked_top_offset(collapsed_scale: f64, scale: f64, tuck_style: TuckStyle, lip: Option<f64>) -> i32 {
    let height = COLLAPSED_ISLAND_HEIGHT * collapsed_scale;
    match tuck_style.visible_height(lip) {
        Some(visible) => -((height - visible).max(0.0) * scale).round() as i32,
        None => -(height * scale).ceil() as i32,
    }
}
pub(super) const PASSTHROUGH_FAST_TICK: Duration = Duration::from_millis(12);
pub(super) const PASSTHROUGH_IDLE_TICK: Duration = Duration::from_millis(48);
pub(super) const PASSTHROUGH_HIDDEN_TICK: Duration = Duration::from_millis(240);
const PASSTHROUGH_WAKE_MARGIN: f64 = 120.0;
pub(super) const DIM_WAKE_MARGIN: f64 = 24.0;
pub(super) const DIM_CURSOR_MOVE_THRESHOLD: f64 = 2.0;

#[derive(Debug, Default, Clone, Copy)]
pub(super) struct DimWakeTracker {
    active: bool,
    parked_near: bool,
    last_near: bool,
    dimmed_at: Option<(f64, f64)>,
}

impl DimWakeTracker {
    pub(super) fn poll(&mut self, dimmed: bool, near_or_inside: bool, cursor: Option<(f64, f64)>) -> bool {
        if !dimmed {
            self.active = false;
            self.parked_near = false;
            self.last_near = near_or_inside;
            self.dimmed_at = None;
            return false;
        }
        if !self.active {
            self.active = true;
            if near_or_inside && !self.last_near {
                self.active = false;
                self.last_near = true;
                return true;
            }
            self.parked_near = near_or_inside;
            self.last_near = near_or_inside;
            self.dimmed_at = cursor;
            return false;
        }
        self.last_near = near_or_inside;
        if !near_or_inside {
            self.parked_near = false;
            return false;
        }
        let woke = if !self.parked_near {
            true
        } else if let (Some((x, y)), Some((ox, oy))) = (cursor, self.dimmed_at) {
            (x - ox).hypot(y - oy) >= DIM_CURSOR_MOVE_THRESHOLD
        } else {
            false
        };
        if woke {
            self.active = false;
            self.parked_near = false;
            self.dimmed_at = None;
        }
        woke
    }
}

pub(super) fn should_ignore_cursor(state: IslandWindowState, is_inside: bool, is_on_banner: bool) -> bool {
    if state.game_strip_passthrough() {
        return true;
    }
    if is_on_banner {
        return false;
    }
    if state.dimmed_passthrough() {
        return true;
    }
    !is_inside
}

pub(super) fn hover_inside(state: IslandWindowState, raw_inside: bool) -> bool {
    raw_inside && !state.pointer_passthrough()
}

pub(super) fn cursor_near_stage(
    window_left: f64,
    window_top: f64,
    window_width: f64,
    window_height: f64,
    cursor_x: f64,
    cursor_y: f64,
) -> bool {
    let margin = PASSTHROUGH_WAKE_MARGIN * (window_width / stage_width()).max(1.0);
    cursor_x >= window_left - margin
        && cursor_x <= window_left + window_width + margin
        && cursor_y >= window_top - margin
        && cursor_y <= window_top + window_height + margin
}

pub(super) fn passthrough_sleep_duration(visible: bool, active: bool) -> Duration {
    if !visible {
        PASSTHROUGH_HIDDEN_TICK
    } else if active {
        PASSTHROUGH_FAST_TICK
    } else {
        PASSTHROUGH_IDLE_TICK
    }
}

pub(super) static POSITION_ANIMATION_GENERATION: AtomicU64 = AtomicU64::new(0);
static RUNNING_SLIDE: Mutex<Option<(u64, (i32, i32))>> = Mutex::new(None);
pub(super) fn sliding() -> bool { RUNNING_SLIDE.lock().unwrap_or_else(PoisonError::into_inner).is_some() }
pub(super) fn continues_slide(running: Option<(u64, (i32, i32))>, current_generation: u64, target: (i32, i32), animate: bool) -> bool {
    !animate && running == Some((current_generation, target))
}
static STAGE_SHRINK_GENERATION: AtomicU64 = AtomicU64::new(0);
static STAGE_GEOMETRY_SYNCED: AtomicBool = AtomicBool::new(false);

pub(super) fn stage_geometry_synced() -> bool {
    STAGE_GEOMETRY_SYNCED.load(Ordering::SeqCst)
}

pub(super) fn stage_height_for(state: IslandWindowState) -> f64 {
    super::stage_height::stage_height_for(state)
}

fn side_stage_height_key(state: IslandWindowState) -> Option<(Edge, u64)> {
    let edge = state
        .custom_position
        .and_then(|position| super::side::stored_side(position).map(|(edge, _)| edge))
        .or_else(|| state.side())?;
    let mut sided = state;
    sided.attached_edge = Some(edge);
    Some((edge, (sided.base_size().1 * sided.active_scale()).to_bits()))
}

pub(super) fn stage_geometry_inputs_changed(
    previous: &IslandWindowState,
    next: &IslandWindowState,
) -> bool {
    stage_height_for(*previous).to_bits() != stage_height_for(*next).to_bits()
        || stage_width_for(*previous).to_bits() != stage_width_for(*next).to_bits()
        || side_stage_height_key(*previous) != side_stage_height_key(*next)
        || previous.is_tucked != next.is_tucked
        || previous.tuck_style != next.tuck_style
        || previous.tuck_lip_height.map(f64::to_bits) != next.tuck_lip_height.map(f64::to_bits)
        || previous.collapsed_scale.to_bits() != next.collapsed_scale.to_bits()
        || previous.margin_y.to_bits() != next.margin_y.to_bits()
        || previous.under_menu_bar != next.under_menu_bar
        || previous.custom_position != next.custom_position
        || previous.out_at_top != next.out_at_top
        || previous.is_dragging != next.is_dragging
        || previous.attached_edge != next.attached_edge
        || previous.monitor_follow != next.monitor_follow
        || previous.followed_monitor != next.followed_monitor
        || previous.fit_notch != next.fit_notch
        || previous.auto_form != next.auto_form
        || (super::taskbar::wanted(*next) && taskbar_inputs(previous) != taskbar_inputs(next))
}

fn taskbar_inputs(state: &IslandWindowState) -> (u64, u64) {
    (state.collapsed_width.to_bits(), state.collapsed_height.to_bits())
}

pub(super) fn should_apply_stage_geometry(
    previous: &IslandWindowState,
    next: &IslandWindowState,
    stage_synced: bool,
) -> bool {
    !stage_synced || stage_geometry_inputs_changed(previous, next)
}

pub(crate) fn apply_stage_geometry(
    window: &WebviewWindow,
    state: IslandWindowState,
    animate_position: bool,
) -> Result<(), String> {
    let stage_height = stage_height_for(state);
    let anchored_below = state.attached_edge == Some(Edge::Bottom)
        || state.custom_position.is_some_and(super::bottom_edge::is_bottom);

    let shift = resize_stage(window, LogicalSize::new(stage_width_for(state), stage_height), anchored_below, state.stage_shrink_delay())?;
    if state.is_dragging {
        return Ok(());
    }
    let state = shift_custom_position(state, shift);
    let result = apply_stage_position(window, state, stage_height, animate_position);
    if result.is_ok() {
        STAGE_GEOMETRY_SYNCED.store(true, Ordering::SeqCst);
    }
    result
}

fn apply_stage_position(
    window: &WebviewWindow,
    state: IslandWindowState,
    stage_height: f64,
    animate_position: bool,
) -> Result<(), String> {

    let current_monitor = window
        .current_monitor()
        .map_err(|error| error.to_string())?;
    let primary_monitor = window
        .primary_monitor()
        .map_err(|error| error.to_string())?;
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

    let state = super::notch::resolve(window, &monitor, state);
    let scale = screen::monitor_scale(&monitor);
    let monitor_position = screen::monitor_origin(&monitor);
    let monitor_size = screen::monitor_size(&monitor);
    let physical_width = (stage_width() * scale).round() as i32;
    let physical_top_offset = (state.margin_y * scale).round() as i32;
    let tucked_top_offset = tucked_top_offset(state.collapsed_scale, scale, state.tuck_style, state.tuck_lip_height);
    let top_inset = super::top_edge::top_edge(&monitor, super::notch::under_menu_bar(window, &monitor, state)).y - monitor_position.y;
    let centered_x = crate::dev_lane::stage_x(
        (monitor_position.x, monitor_position.y + top_inset, monitor_size.width as i32),
        (physical_width, (stage_height * scale).round() as i32),
        scale,
    );
    let normal_y = monitor_position.y + top_inset + physical_top_offset;
    let notch = super::notch::settle(window, &monitor, state);
    let top_is_outer = super::top_edge::is_outer_monitor(window, &monitor);
    super::top_edge::set_tuck_clipped(window, !top_is_outer);
    let bottom_is_outer = super::bottom_edge::is_outer_monitor(window, &monitor);
    let tucked_y = super::top_edge::tuck_y(monitor_position.y, top_inset, normal_y, tucked_top_offset, notch, scale, top_is_outer);
    let mut positioned_state = state;
    positioned_state.notch = notch;
    positioned_state.top_tuck_clipped = !top_is_outer;
    if !has_custom_monitor {
        positioned_state.custom_position = None;
    }
    let side = positioned_state.custom_position.and_then(super::side::stored_side);
    let bottom = positioned_state.custom_position.filter(|position| super::bottom_edge::is_bottom(*position));
    let stage_size = (physical_width, (stage_height * scale).round() as i32);
    let on_taskbar = super::taskbar::stage_position(window, &monitor, positioned_state, stage_size);
    let bottom_tuck_clipped = bottom.is_some() && on_taskbar.is_none() && !bottom_is_outer;
    super::bottom_edge::set_tuck_clipped(window, bottom_tuck_clipped);
    positioned_state.bottom_tuck_clipped = bottom_tuck_clipped;
    let (x, y) = match (side, bottom) {
        (Some((edge, along)), _) => {
            let mut sided = positioned_state;
            sided.attached_edge = Some(edge);
            super::edge::set_attached(window, Some(edge));
            let work = screen::monitor_work_rect(&monitor);
            super::side::stage_position(edge, along, work, physical_width, super::side::island_height(sided, scale))
        }
        (_, Some(position)) => {
            super::edge::set_attached(window, Some(Edge::Bottom));
            let tuck_depth = super::bottom_edge::tuck_depth(state.is_tucked, tucked_top_offset, bottom_is_outer);
            let work = screen::monitor_work_rect(&monitor);
            on_taskbar.unwrap_or((position.x, super::bottom_edge::stage_y(work, stage_size.1, tuck_depth)))
        }
        _ => {
            positioned_state.custom_position = shown_custom_position(positioned_state, normal_y);
            super::top_edge::sync_from_stage(window, positioned_state, monitor_position.y + top_inset);
            resolve_stage_position(positioned_state, centered_x, normal_y, tucked_y)
        }
    };

    let running = *RUNNING_SLIDE.lock().unwrap_or_else(PoisonError::into_inner);
    if continues_slide(running, POSITION_ANIMATION_GENERATION.load(Ordering::SeqCst), (x, y), animate_position) {
        return Ok(());
    }
    let generation = POSITION_ANIMATION_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let target = PhysicalPosition::new(x, y);
    let start = screen::window_position(window)?;
    if start == target {
        return Ok(());
    }
    if !animate_position {
        return screen::set_window_position(window, target);
    }

    *RUNNING_SLIDE.lock().unwrap_or_else(PoisonError::into_inner) = Some((generation, (x, y)));
    let window = window.clone();
    thread::spawn(move || {
        let started_at = Instant::now();
        loop {
            if POSITION_ANIMATION_GENERATION.load(Ordering::SeqCst) != generation {
                break;
            }
            let progress = (started_at.elapsed().as_secs_f64()
                / POSITION_ANIMATION_DURATION.as_secs_f64())
            .min(1.0);
            let position = interpolate_stage_position(start, target, progress);
            if let Err(error) = screen::set_window_position(&window, position) {
                eprintln!("Failed to animate island position: {error}");
                break;
            }
            if progress >= 1.0 {
                break;
            }
            thread::sleep(Duration::from_millis(8));
        }
        let mut running = RUNNING_SLIDE.lock().unwrap_or_else(PoisonError::into_inner);
        if running.is_some_and(|(owner, _)| owner == generation) {
            *running = None;
        }
    });
    Ok(())
}

fn resize_stage(window: &WebviewWindow, stage_size: LogicalSize<f64>, immediate: bool, shrink_delay: Duration) -> Result<i32, String> {
    let generation = STAGE_SHRINK_GENERATION.fetch_add(1, Ordering::SeqCst) + 1;
    let scale_factor = window.scale_factor().map_err(|error| error.to_string())?;
    let current = window.inner_size().map_err(|error| error.to_string())?;
    let target = stage_size.to_physical::<u32>(scale_factor);
    if current == target {
        return Ok(commit_stage_width(window, stage_size.width));
    }
    let width_grows = target.width >= current.width;
    let height_grows = target.height >= current.height;
    if immediate || (width_grows && height_grows) {
        window
            .set_size(Size::Logical(stage_size))
            .map_err(|error| error.to_string())?;
        return Ok(commit_stage_width(window, stage_size.width));
    }

    let width_now = if width_grows { stage_size.width } else { stage_width() };
    let height_now = if height_grows { stage_size.height } else { f64::from(current.height) / scale_factor };
    let size_now = LogicalSize::new(width_now, height_now);
    let mut shift = 0;
    if size_now.to_physical::<u32>(scale_factor) != current {
        window
            .set_size(Size::Logical(size_now))
            .map_err(|error| error.to_string())?;
        shift = commit_stage_width(window, width_now);
    }

    let window = window.clone();
    thread::spawn(move || {
        thread::sleep(shrink_delay);
        let stage = window.clone();
        if let Err(error) = window.run_on_main_thread(move || shrink_stage(&stage, stage_size, generation)) {
            eprintln!("Failed to shrink island stage: {error}");
        }
    });
    Ok(shift)
}

fn shrink_stage(window: &WebviewWindow, stage_size: LogicalSize<f64>, generation: u64) {
    if STAGE_SHRINK_GENERATION.load(Ordering::SeqCst) != generation {
        return;
    }
    if let Err(error) = window.set_size(Size::Logical(stage_size)) {
        eprintln!("Failed to shrink island stage: {error}");
        return;
    }
    #[cfg(target_os = "macos")]
    super::glass::refresh_glass(window);
    let shifted = commit_stage_width(window, stage_size.width) != 0;
    let state = read_window_state();
    if !shifted || state.is_dragging {
        return;
    }
    if let Err(error) = apply_stage_position(window, state, stage_size.height, false) {
        eprintln!("Failed to recentre the island stage: {error}");
    }
}

pub(super) fn interpolate_stage_position(
    start: PhysicalPosition<i32>,
    target: PhysicalPosition<i32>,
    progress: f64,
) -> PhysicalPosition<i32> {
    let eased = 1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3);
    PhysicalPosition::new(
        (start.x as f64 + (target.x as f64 - start.x as f64) * eased).round() as i32,
        (start.y as f64 + (target.y as f64 - start.y as f64) * eased).round() as i32,
    )
}

pub(super) fn monitor_for_island_position(
    window: &WebviewWindow,
    position: IslandPosition,
) -> Result<Option<Monitor>, String> {
    let monitors = window
        .available_monitors()
        .map_err(|error| error.to_string())?;

    Ok(monitors.into_iter().find(|monitor| {
        let scale = screen::monitor_scale(monitor);
        let (island_center_x, island_center_y) = position.center(stage_width(), scale);
        let monitor_position = screen::monitor_origin(monitor);
        let monitor_size = screen::monitor_size(monitor);

        island_center_x >= monitor_position.x as f64
            && island_center_x < (monitor_position.x + monitor_size.width as i32) as f64
            && island_center_y >= monitor_position.y as f64
            && island_center_y < (monitor_position.y + monitor_size.height as i32) as f64
    }))
}

pub(super) fn monitor_at(window: &WebviewWindow, (x, y): (i32, i32)) -> Result<Option<Monitor>, String> {
    let monitors = window.available_monitors().map_err(|error| error.to_string())?;
    Ok(monitors.into_iter().find(|monitor| {
        let (position, size) = (screen::monitor_origin(monitor), screen::monitor_size(monitor));
        contains((position.x, position.y, size.width as i32, size.height as i32), (x, y))
    }))
}

pub(super) fn contains((left, top, width, height): (i32, i32, i32, i32), (x, y): (i32, i32)) -> bool {
    x >= left && x < left + width && y >= top && y < top + height
}

pub(super) fn work_area_top_inset(monitor_top: i32, work_area_top: i32) -> i32 {
    (work_area_top - monitor_top).max(0)
}

pub(super) fn out_at_top_after(
    out_at_top: bool,
    was_tucked: bool,
    was_expanded: bool,
    is_tucked: bool,
    mode: IslandMode,
) -> bool {
    if is_tucked {
        false
    } else if was_tucked {
        true
    } else {
        out_at_top && !(was_expanded && matches!(mode, IslandMode::Collapsed))
    }
}

pub(super) fn shown_custom_position(state: IslandWindowState, normal_y: i32) -> Option<IslandPosition> {
    state.custom_position.map(|position| {
        if state.out_at_top && !state.is_tucked {
            IslandPosition::at(position.x, position.y.min(normal_y))
        } else {
            position
        }
    })
}

pub(super) fn resolve_stage_position(
    state: IslandWindowState,
    centered_x: i32,
    normal_y: i32,
    tucked_y: i32,
) -> (i32, i32) {
    match (state.custom_position, state.is_tucked) {
        (Some(position), true) => (position.x, tucked_y),
        (Some(position), false) => (position.x, position.y),
        (None, true) => (centered_x, tucked_y),
        (None, false) => (centered_x, normal_y),
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "a point and the notch's rectangle, two radii and their shape, all plain values"
)]
pub(super) fn point_in_notch(
    x: f64,
    y: f64,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    radius: f64,
    top_radius: f64,
    shape: CornerShape,
) -> bool {
    let right = left + width;
    let bottom = top + height;

    if x < left || x > right || y < top || y > bottom {
        return false;
    }

    let top_radius = top_radius.min(width / 2.0).min(height / 2.0);
    if y < top + top_radius && (x < left + top_radius || x > right - top_radius) {
        let center_x = if x < left + top_radius { left + top_radius } else { right - top_radius };
        let dx = x - center_x;
        let dy = y - (top + top_radius);
        return shape.contains(dx, dy, top_radius);
    }

    let radius = radius.min(width / 2.0).min(height);
    if y <= bottom - radius || (x >= left + radius && x <= right - radius) {
        return true;
    }
    let center_x = if x < left + radius {
        left + radius
    } else if x > right - radius {
        right - radius
    } else {
        x
    };
    let center_y = y.min(bottom - radius);
    let dx = x - center_x;
    let dy = y - center_y;

    shape.contains(dx, dy, radius)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct IslandOnScreen {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
    pub expanded: bool,
}

pub(super) fn island_rect(
    window_left: f64,
    window_top: f64,
    window_width: f64,
    window_height: f64,
    state: IslandWindowState,
) -> IslandOnScreen {
    let physical_scale = window_width / stage_width();
    let (base_width, base_height) = state.base_size();
    let width = base_width * state.active_scale() * physical_scale;
    let height = state
        .top_tuck_clipped_height()
        .or_else(|| state.bottom_tuck_clipped_height())
        .map_or(base_height * state.active_scale() * physical_scale, |clipped| clipped * physical_scale);
    IslandOnScreen {
        left: window_left + island_left_in_stage(state.side(), window_width, width),
        top: window_top + island_top_in_stage(state.attached_edge, window_height, height),
        width,
        height,
        expanded: matches!(state.mode, IslandMode::Expanded),
    }
}

pub(super) fn island_left_in_stage(side: Option<Edge>, window_width: f64, island_width: f64) -> f64 {
    match side {
        Some(Edge::Left) => 0.0,
        Some(Edge::Right) => window_width - island_width,
        _ => (window_width - island_width) / 2.0,
    }
}

pub(super) fn island_top_in_stage(edge: Option<Edge>, window_height: f64, island_height: f64) -> f64 {
    match edge {
        Some(Edge::Bottom) => (window_height - island_height).max(0.0),
        _ => 0.0,
    }
}

pub(super) fn stage_point(window_left: f64, window_top: f64, window_width: f64, cursor_x: f64, cursor_y: f64) -> (f64, f64) {
    let physical_scale = window_width / stage_width();
    let round = |value: f64| (value * 10.0).round() / 10.0;
    (round((cursor_x - window_left) / physical_scale), round((cursor_y - window_top) / physical_scale))
}

const GAZE_NEAR_STEP: f64 = 4.0;
const GAZE_FAR_STEP: f64 = 24.0;

pub(super) fn gaze_cursor_point((x, y): (f64, f64), near_stage: bool) -> (f64, f64) {
    let step = if near_stage { GAZE_NEAR_STEP } else { GAZE_FAR_STEP };
    ((x / step).round() * step, (y / step).round() * step)
}

pub(super) fn cursor_near_island(
    window_left: f64,
    window_top: f64,
    window_width: f64,
    window_height: f64,
    cursor_x: f64,
    cursor_y: f64,
    state: IslandWindowState,
) -> bool {
    if state.is_tucked {
        return cursor_on_island(window_left, window_top, window_width, window_height, cursor_x, cursor_y, state);
    }
    let rect = island_rect(window_left, window_top, window_width, window_height, state);
    let physical_scale = window_width / stage_width();
    let margin = DIM_WAKE_MARGIN * physical_scale;
    cursor_x >= rect.left - margin
        && cursor_x <= rect.left + rect.width + margin
        && cursor_y >= rect.top - margin
        && cursor_y <= rect.top + rect.height + margin
}

pub(super) fn cursor_on_island(
    window_left: f64,
    window_top: f64,
    window_width: f64,
    window_height: f64,
    cursor_x: f64,
    cursor_y: f64,
    state: IslandWindowState,
) -> bool {
    let physical_scale = window_width / stage_width();
    let local_x = cursor_x - window_left;
    let local_y = cursor_y - window_top;

    let (base_width, base_height) = state.base_size();
    let island_width = base_width * state.active_scale() * physical_scale;
    let island_height = base_height * state.active_scale() * physical_scale;
    let island_left = island_left_in_stage(state.side(), window_width, island_width);
    let island_top = island_top_in_stage(state.attached_edge, window_height, island_height);
    let radius = state.bottom_corner_radius() * state.active_scale() * physical_scale;
    let top_radius = state.top_corner_radius() * state.active_scale() * physical_scale;

    if let Some(side) = state.side() {
        let depth = match side {
            Edge::Right => island_left + island_width - local_x,
            _ => local_x - island_left,
        };
        if state.is_side_handle() && state.tuck_style == TuckStyle::Hidden && state.notch.is_none() {
            let hotzone = TUCKED_HIDDEN_HOTZONE_HEIGHT * physical_scale;
            return depth >= 0.0 && depth <= hotzone && local_y >= island_top && local_y <= island_top + island_height;
        }
        return point_in_notch(local_y, depth, 0.0, 0.0, island_height, island_width, radius, 0.0, state.corner_shape);
    }

    let clipped = state.top_tuck_clipped_height().or_else(|| state.bottom_tuck_clipped_height());
    if state.is_tucked && state.tuck_style == TuckStyle::Hidden && state.notch.is_none() {
        if local_x < island_left || local_x > island_left + island_width { return false; }
        let hotzone = TUCKED_HIDDEN_HOTZONE_HEIGHT * physical_scale;
        let hidden_depth = if clipped.is_some() { 0.0 } else { island_height.ceil() };
        return if state.attached_edge == Some(Edge::Bottom) {
            local_y >= (window_height - hidden_depth).max(0.0) - hotzone && local_y <= window_height
        } else {
            local_y >= 0.0 && local_y <= hidden_depth + hotzone
        };
    }
    let (hit_height, hit_top, hit_radius, hit_top_radius) = match clipped {
        Some(visible) => {
            let height = visible * physical_scale;
            let top = island_top_in_stage(state.attached_edge, window_height, height);
            let corner = (state.bottom_corner_radius() * state.active_scale()).min(visible) * physical_scale;
            (height, top, corner, 0.0)
        }
        None => (island_height, island_top, radius, if state.attached_edge == Some(Edge::Bottom) { 0.0 } else { top_radius }),
    };
    let hit_y = if state.attached_edge == Some(Edge::Bottom) { 2.0 * hit_top + hit_height - local_y } else { local_y };
    point_in_notch(local_x, hit_y, island_left, hit_top, island_width, hit_height, hit_radius, hit_top_radius, state.corner_shape)
}
