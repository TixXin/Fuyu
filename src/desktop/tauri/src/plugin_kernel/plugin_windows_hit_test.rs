use std::{
    collections::BTreeMap,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex, OnceLock, PoisonError,
    },
    thread,
    time::Duration,
};

use plugin_base::ServeError;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::island::screen;

pub(crate) const MIN_SIDE: f64 = 48.0;
pub(crate) const MAX_SIDE: f64 = 4096.0;
pub(crate) const MIN_OPACITY: f64 = 0.15;
pub(crate) const MAX_OPACITY: f64 = 1.0;
pub(crate) const MAX_INTERACTIVE_RECTS: usize = 64;
const CURSOR_OFFSET: f64 = 12.0;
const HIT_MARGIN_LOGICAL: f64 = 2.0;
const ACTIVE_POLL_MS: u64 = 24;
const IDLE_POLL_MS: u64 = 48;

#[derive(Debug, Clone, Copy, PartialEq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct InteractiveRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub(in crate::plugin_kernel) struct DisplayWorkArea {
    pub id: String,
    pub monitor_key: String,
    pub name: Option<String>,
    pub primary: bool,
    pub bounds_x: f64,
    pub bounds_y: f64,
    pub bounds_width: f64,
    pub bounds_height: f64,
    pub work_x: f64,
    pub work_y: f64,
    pub work_width: f64,
    pub work_height: f64,
}

impl DisplayWorkArea {
    fn contains_point(&self, x: f64, y: f64) -> bool {
        x >= self.bounds_x
            && x < self.bounds_x + self.bounds_width
            && y >= self.bounds_y
            && y < self.bounds_y + self.bounds_height
    }

    fn center_distance(&self, x: f64, y: f64) -> f64 {
        let cx = self.bounds_x + self.bounds_width / 2.0;
        let cy = self.bounds_y + self.bounds_height / 2.0;
        (cx - x).hypot(cy - y)
    }
}

pub(super) fn check_side(method: &str, name: &str, value: f64) -> Result<f64, ServeError> {
    if !value.is_finite() || value <= 0.0 {
        return Err(ServeError::bad_params(method, format!("{name} must be a positive number")));
    }
    Ok(value.clamp(MIN_SIDE, MAX_SIDE))
}

pub(super) fn check_coord(method: &str, name: &str, value: Option<f64>) -> Result<(), ServeError> {
    if value.is_some_and(|coord| !coord.is_finite()) {
        return Err(ServeError::bad_params(method, format!("{name} must be a finite number")));
    }
    Ok(())
}

pub(super) fn check_opacity(method: &str, value: Option<f64>) -> Result<Option<f64>, ServeError> {
    let Some(opacity) = value else {
        return Ok(None);
    };
    if !opacity.is_finite() || !(MIN_OPACITY..=MAX_OPACITY).contains(&opacity) {
        return Err(ServeError::bad_params(
            method,
            format!("opacity must be a finite number between {MIN_OPACITY} and {MAX_OPACITY}"),
        ));
    }
    Ok(Some(opacity))
}

pub(super) fn check_anchor(method: &str, value: Option<&str>) -> Result<Option<String>, ServeError> {
    match value.map(str::trim) {
        None | Some("") => Ok(None),
        Some("cursor") => Ok(Some("cursor".to_owned())),
        Some(_) => Err(ServeError::bad_params(method, "anchor must be cursor")),
    }
}

pub(super) fn check_interactive_rects(
    method: &str,
    rects: Option<Vec<InteractiveRect>>,
) -> Result<Option<Vec<InteractiveRect>>, ServeError> {
    let Some(rects) = rects else {
        return Ok(None);
    };
    if rects.len() > MAX_INTERACTIVE_RECTS {
        return Err(ServeError::bad_params(
            method,
            format!("interactiveRects can have at most {MAX_INTERACTIVE_RECTS} rectangles"),
        ));
    }
    for rect in &rects {
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return Err(ServeError::bad_params(
                method,
                "interactiveRects entries require finite x, y and positive width, height",
            ));
        }
    }
    Ok(Some(rects))
}

pub(super) fn find_display<'a>(displays: &'a [DisplayWorkArea], display_id: &str) -> Option<&'a DisplayWorkArea> {
    let target = display_id.trim();
    if target.is_empty() || displays.is_empty() {
        return None;
    }
    if target.eq_ignore_ascii_case("primary") {
        return displays.iter().find(|d| d.primary).or_else(|| displays.first());
    }
    if let Some(found) = displays.iter().find(|d| d.id == target || d.monitor_key == target) {
        return Some(found);
    }
    if let Some(found) = displays
        .iter()
        .find(|d| d.name.as_deref().is_some_and(|name| name.eq_ignore_ascii_case(target)))
    {
        return Some(found);
    }
    if let Some(rest) = target.strip_prefix("display-") {
        if let Ok(one_based) = rest.parse::<usize>() {
            if one_based >= 1 {
                return displays.get(one_based - 1);
            }
        }
    }
    if let Ok(index) = target.parse::<usize>() {
        return displays.get(index);
    }
    None
}

pub(super) fn clamp_to_work_area(x: f64, y: f64, width: f64, height: f64, display: &DisplayWorkArea) -> (f64, f64) {
    let max_x = (display.work_x + display.work_width - width).max(display.work_x);
    let max_y = (display.work_y + display.work_height - height).max(display.work_y);
    (x.clamp(display.work_x, max_x), y.clamp(display.work_y, max_y))
}

pub(in crate::plugin_kernel) fn resolve_window_position(
    explicit: Option<(f64, f64)>,
    anchor: Option<&str>,
    display_id: Option<&str>,
    size: (f64, f64),
    cursor: Option<(f64, f64)>,
    displays: &[DisplayWorkArea],
) -> Option<(f64, f64)> {
    let (width, height) = size;
    if anchor == Some("cursor") {
        let (cx, cy) = cursor?;
        let display = displays
            .iter()
            .find(|d| d.contains_point(cx, cy))
            .or_else(|| displays.iter().min_by(|a, b| a.center_distance(cx, cy).total_cmp(&b.center_distance(cx, cy))));
        let raw_x = cx + CURSOR_OFFSET;
        let raw_y = cy + CURSOR_OFFSET;
        return Some(match display {
            Some(area) => clamp_to_work_area(raw_x, raw_y, width, height, area),
            None => (raw_x, raw_y),
        });
    }
    if let Some(id) = display_id.map(str::trim).filter(|s| !s.is_empty()) {
        let display = find_display(displays, id)
            .or_else(|| displays.iter().find(|d| d.primary))
            .or_else(|| displays.first())?;
        let (raw_x, raw_y) = match explicit {
            Some((ox, oy)) => (display.work_x + ox, display.work_y + oy),
            None => (
                display.work_x + (display.work_width - width) / 2.0,
                display.work_y + (display.work_height - height) / 2.0,
            ),
        };
        return Some(clamp_to_work_area(raw_x, raw_y, width, height, display));
    }
    explicit
}

pub(super) fn point_in_interactive_rects(
    window_left: f64,
    window_top: f64,
    scale: f64,
    rects: &[InteractiveRect],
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
        rect.x.is_finite()
            && rect.y.is_finite()
            && rect.width.is_finite()
            && rect.height.is_finite()
            && rect.width > 0.0
            && rect.height > 0.0
            && logical_x >= rect.x - HIT_MARGIN_LOGICAL
            && logical_x <= rect.x + rect.width + HIT_MARGIN_LOGICAL
            && logical_y >= rect.y - HIT_MARGIN_LOGICAL
            && logical_y <= rect.y + rect.height + HIT_MARGIN_LOGICAL
    })
}

#[derive(Clone)]
struct HitTestTarget {
    rects: Vec<InteractiveRect>,
    last_pass_through: Option<bool>,
}

static TARGETS: OnceLock<Mutex<BTreeMap<String, HitTestTarget>>> = OnceLock::new();
static WORKER_RUNNING: AtomicBool = AtomicBool::new(false);

fn targets() -> &'static Mutex<BTreeMap<String, HitTestTarget>> {
    TARGETS.get_or_init(|| Mutex::new(BTreeMap::new()))
}

pub(in crate::plugin_kernel) fn sync_target(app: &AppHandle, label: &str, rects: Vec<InteractiveRect>) {
    if rects.is_empty() {
        remove_target(label);
        return;
    }
    {
        let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
        guard.insert(
            label.to_owned(),
            HitTestTarget {
                rects,
                last_pass_through: None,
            },
        );
    }
    ensure_worker(app);
}

pub(in crate::plugin_kernel) fn remove_target(label: &str) {
    let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
    guard.remove(label);
}

pub(super) fn clear_all() {
    let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
    guard.clear();
}

#[cfg(test)]
pub(super) fn active_target_count() -> usize {
    targets().lock().unwrap_or_else(PoisonError::into_inner).len()
}

fn poll_once(app: &AppHandle, snapshot: &[(String, HitTestTarget)]) -> bool {
    let cursor = screen::cursor_position();
    let mut any_hit = false;
    let mut stale = Vec::new();
    let mut updates = Vec::new();
    for (label, target) in snapshot {
        let Some(window) = app.get_webview_window(label) else {
            stale.push(label.clone());
            continue;
        };
        let hit = match (cursor, screen::window_position(&window), screen::window_scale(&window)) {
            (Some((cx, cy)), Ok(origin), Ok(scale)) => {
                point_in_interactive_rects(f64::from(origin.x), f64::from(origin.y), scale, &target.rects, cx, cy)
            }
            _ => false,
        };
        if hit {
            any_hit = true;
        }
        let pass_through = !hit;
        if target.last_pass_through != Some(pass_through) && window.set_ignore_cursor_events(pass_through).is_ok() {
            updates.push((label.clone(), pass_through));
        }
    }
    if !stale.is_empty() || !updates.is_empty() {
        let mut guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
        for label in stale {
            guard.remove(&label);
        }
        for (label, pass_through) in updates {
            if let Some(entry) = guard.get_mut(&label) {
                entry.last_pass_through = Some(pass_through);
            }
        }
    }
    any_hit
}

fn ensure_worker(app: &AppHandle) {
    if WORKER_RUNNING
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_err()
    {
        return;
    }
    let handle = app.clone();
    let spawned = thread::Builder::new().name("plugin-window-hit-test".into()).spawn(move || {
        loop {
            let snapshot: Vec<(String, HitTestTarget)> = {
                let guard = targets().lock().unwrap_or_else(PoisonError::into_inner);
                if guard.is_empty() {
                    WORKER_RUNNING.store(false, Ordering::SeqCst);
                    break;
                }
                guard.iter().map(|(label, target)| (label.clone(), target.clone())).collect()
            };
            #[cfg(target_os = "macos")]
            let any_hit = objc2::rc::autoreleasepool(|_| poll_once(&handle, &snapshot));
            #[cfg(not(target_os = "macos"))]
            let any_hit = poll_once(&handle, &snapshot);
            thread::sleep(Duration::from_millis(if any_hit { ACTIVE_POLL_MS } else { IDLE_POLL_MS }));
        }
        let has_more = !targets().lock().unwrap_or_else(PoisonError::into_inner).is_empty();
        if has_more {
            ensure_worker(&handle);
        }
    });
    if spawned.is_err() {
        WORKER_RUNNING.store(false, Ordering::SeqCst);
    }
}
