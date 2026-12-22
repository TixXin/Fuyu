use serde::{Deserialize, Serialize};

pub(crate) const WINDOW_LABEL_PREFIX: &str = "desktop-widgets-";
const HIT_MARGIN_LOGICAL: f64 = 2.0;
const OCCLUSION_COVERAGE_NUMERATOR: i64 = 92;
const OCCLUSION_COVERAGE_DENOMINATOR: i64 = 100;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WidgetRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub(crate) const MIN_FRAME_LOGICAL: f64 = 64.0;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CanvasFramePayload {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub work_width: f64,
    pub work_height: f64,
    pub work_x: f64,
    pub work_y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DesktopCursorTarget {
    pub monitor_key: String,
    pub logical_x: f64,
    pub logical_y: f64,
    pub work_width: f64,
    pub work_height: f64,
}

pub(crate) struct MonitorSample {
    pub key: String,
    pub bounds: (i32, i32, i32, i32),
    pub work: (i32, i32, i32, i32),
    pub scale: f64,
}

fn clamp_axis(start: f64, size: f64, limit: f64) -> (f64, f64) {
    let limit = limit.max(1.0);
    let min = MIN_FRAME_LOGICAL.min(limit);
    let from = if start.is_finite() { start.floor().max(0.0) } else { 0.0 };
    let to = if size.is_finite() { (from + size.max(0.0)).ceil() } else { limit };
    let to = to.max(from + min).min(limit);
    let from = from.min((to - min).max(0.0));
    (from, (to - from).max(min))
}

pub(crate) fn clamp_frame(frame: CanvasFrame, work_width: f64, work_height: f64) -> CanvasFrame {
    let (x, width) = clamp_axis(frame.x, frame.width, work_width);
    let (y, height) = clamp_axis(frame.y, frame.height, work_height);
    CanvasFrame { x, y, width, height }
}

pub(crate) fn frame_to_physical(
    work: (i32, i32, i32, i32),
    scale: f64,
    frame: CanvasFrame,
) -> (i32, i32, u32, u32) {
    let factor = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let (work_x, work_y, work_w, work_h) = work;
    let left = (frame.x * factor).round() as i32;
    let top = (frame.y * factor).round() as i32;
    let width = ((frame.width * factor).round() as i32).clamp(1, (work_w - left).max(1));
    let height = ((frame.height * factor).round() as i32).clamp(1, (work_h - top).max(1));
    (work_x + left, work_y + top, width as u32, height as u32)
}

pub(crate) fn frame_payload(
    work: (i32, i32, i32, i32),
    scale: f64,
    window: (i32, i32, u32, u32),
) -> CanvasFramePayload {
    let factor = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    CanvasFramePayload {
        x: f64::from(window.0 - work.0) / factor,
        y: f64::from(window.1 - work.1) / factor,
        width: f64::from(window.2) / factor,
        height: f64::from(window.3) / factor,
        work_width: f64::from(work.2) / factor,
        work_height: f64::from(work.3) / factor,
        work_x: f64::from(work.0) / factor,
        work_y: f64::from(work.1) / factor,
    }
}

pub(crate) struct CanvasMove {
    pub(crate) target: (i32, i32, u32, u32),
    pub(crate) growing: bool,
    pub(crate) payload: CanvasFramePayload,
}

pub(crate) fn plan_canvas_move(
    work: (i32, i32, i32, i32),
    scale: f64,
    frame: CanvasFrame,
    size: (u32, u32),
) -> CanvasMove {
    let target = frame_to_physical(work, scale, frame);
    CanvasMove {
        target,
        growing: target.2 > size.0 || target.3 > size.1,
        payload: frame_payload(work, scale, target),
    }
}

pub(crate) fn window_label_for_slot(slot: usize) -> String {
    format!("{WINDOW_LABEL_PREFIX}{slot}")
}

pub(crate) fn is_desktop_widgets_label(label: &str) -> bool {
    label == "desktop-widgets" || label.starts_with(WINDOW_LABEL_PREFIX)
}

pub(crate) fn encode_query_component(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for byte in raw.as_bytes() {
        let safe = byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~');
        if safe {
            out.push(char::from(*byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub(crate) fn canvas_url_for_monitor(monitor_key: &str) -> String {
    format!(
        "index.html?window=desktop-widgets&monitor={}",
        encode_query_component(monitor_key)
    )
}

#[cfg_attr(not(any(target_os = "macos", test)), allow(dead_code))]
pub(crate) fn desktop_window_level(desktop_icon_level: i32) -> i64 {
    i64::from(desktop_icon_level) + 1
}

pub(crate) fn point_in_widget_rects(
    window_left: f64,
    window_top: f64,
    scale: f64,
    rects: &[WidgetRect],
    cursor_x: f64,
    cursor_y: f64,
) -> bool {
    if rects.is_empty() {
        return false;
    }
    let factor = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let logical_x = (cursor_x - window_left) / factor;
    let logical_y = (cursor_y - window_top) / factor;
    rects.iter().any(|rect| {
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return false;
        }
        let left = rect.x - HIT_MARGIN_LOGICAL;
        let top = rect.y - HIT_MARGIN_LOGICAL;
        let right = rect.x + rect.width + HIT_MARGIN_LOGICAL;
        let bottom = rect.y + rect.height + HIT_MARGIN_LOGICAL;
        logical_x >= left && logical_x <= right && logical_y >= top && logical_y <= bottom
    })
}

pub(crate) fn rect_occludes_work_area(window: (i32, i32, i32, i32), work: (i32, i32, i32, i32)) -> bool {
    let (win_left, win_top, win_right, win_bottom) = window;
    let (work_left, work_top, work_width, work_height) = work;
    if work_width <= 0 || work_height <= 0 || win_right <= win_left || win_bottom <= win_top {
        return false;
    }
    let work_right = i64::from(work_left) + i64::from(work_width);
    let work_bottom = i64::from(work_top) + i64::from(work_height);
    let overlap_w = (i64::from(win_right).min(work_right) - i64::from(win_left).max(i64::from(work_left))).max(0);
    let overlap_h = (i64::from(win_bottom).min(work_bottom) - i64::from(win_top).max(i64::from(work_top))).max(0);
    let overlap_area = overlap_w * overlap_h;
    let work_area = i64::from(work_width) * i64::from(work_height);
    overlap_area * OCCLUSION_COVERAGE_DENOMINATOR >= work_area * OCCLUSION_COVERAGE_NUMERATOR
}

#[cfg_attr(not(any(windows, test)), allow(dead_code))]
pub(crate) fn suspend_due(occluded_since_ms: Option<u64>, now_ms: u64, threshold_ms: u64) -> bool {
    occluded_since_ms.is_some_and(|since| now_ms.saturating_sub(since) >= threshold_ms)
}

#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn pick_monitor_index(
    preferred_key: Option<&str>,
    keys: &[String],
    primary_index: Option<usize>,
) -> Option<usize> {
    if keys.is_empty() {
        return None;
    }
    if let Some(found) = preferred_key.and_then(|target| match_monitor_key(target, keys)) {
        return keys.iter().position(|key| key == found);
    }
    primary_index.filter(|&index| index < keys.len()).or(Some(0))
}

pub(crate) fn normalize_requested_keys(
    monitor_key: Option<String>,
    monitor_keys: Option<Vec<String>>,
) -> Vec<String> {
    let mut result = Vec::new();
    let raw = match monitor_keys {
        Some(list) if !list.is_empty() => list,
        _ => monitor_key.into_iter().collect(),
    };
    for key in raw {
        let trimmed = key.trim().to_string();
        if !result.contains(&trimmed) {
            result.push(trimmed);
        }
    }
    result
}

fn monitor_key_origin(key: &str) -> &str {
    key.split(':').next().unwrap_or_default().trim()
}

pub(crate) fn match_monitor_key<'a>(target: &str, connected: &'a [String]) -> Option<&'a str> {
    if target.trim().is_empty() {
        return None;
    }
    if let Some(exact) = connected.iter().find(|key| *key == target) {
        return Some(exact);
    }
    let origin = monitor_key_origin(target);
    let mut same_origin = connected.iter().filter(|key| monitor_key_origin(key) == origin);
    match (same_origin.next(), same_origin.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    }
}

pub(crate) fn resolve_active_monitor_keys(
    requested: &[String],
    connected: &[String],
    primary: Option<&str>,
) -> Vec<String> {
    if connected.is_empty() {
        return Vec::new();
    }
    let fallback = primary
        .filter(|key| connected.iter().any(|candidate| candidate == key))
        .unwrap_or(connected[0].as_str());
    if requested.is_empty() {
        return vec![fallback.to_string()];
    }
    let mut active = Vec::new();
    for key in requested {
        let resolved = match_monitor_key(key, connected).unwrap_or(fallback);
        if !active.iter().any(|existing: &String| existing == resolved) {
            active.push(resolved.to_string());
        }
    }
    active
}

pub(crate) fn resolve_cursor_target(
    cursor: (f64, f64),
    monitors: &[MonitorSample],
) -> Option<DesktopCursorTarget> {
    let (cx, cy) = cursor;
    if !cx.is_finite() || !cy.is_finite() || monitors.is_empty() {
        return None;
    }
    let contains = |work: (i32, i32, i32, i32)| {
        let left = f64::from(work.0);
        let top = f64::from(work.1);
        let right = left + f64::from(work.2.max(1));
        let bottom = top + f64::from(work.3.max(1));
        cx >= left && cx < right && cy >= top && cy < bottom
    };
    let dist_sq = |work: (i32, i32, i32, i32)| {
        let left = f64::from(work.0);
        let top = f64::from(work.1);
        let right = left + f64::from(work.2.max(1));
        let bottom = top + f64::from(work.3.max(1));
        let dx = if cx < left { left - cx } else if cx > right { cx - right } else { 0.0 };
        let dy = if cy < top { top - cy } else if cy > bottom { cy - bottom } else { 0.0 };
        dx * dx + dy * dy
    };
    let monitor = monitors
        .iter()
        .find(|sample| contains(sample.bounds))
        .or_else(|| monitors.iter().find(|sample| contains(sample.work)))
        .or_else(|| {
            monitors.iter().min_by(|a, b| {
                dist_sq(a.bounds)
                    .partial_cmp(&dist_sq(b.bounds))
                    .unwrap_or(std::cmp::Ordering::Equal)
            })
        })?;
    let factor = if monitor.scale.is_finite() && monitor.scale > 0.0 { monitor.scale } else { 1.0 };
    let work = monitor.work;
    Some(DesktopCursorTarget {
        monitor_key: monitor.key.clone(),
        logical_x: (cx - f64::from(work.0)) / factor,
        logical_y: (cy - f64::from(work.1)) / factor,
        work_width: f64::from(work.2.max(1)) / factor,
        work_height: f64::from(work.3.max(1)) / factor,
    })
}
