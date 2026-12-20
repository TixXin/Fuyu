use serde::{Deserialize, Deserializer, Serialize};
use std::{collections::BTreeMap, fs};
use tauri::{AppHandle, Manager, Monitor};

use super::sizing::{
    is_legacy_default, is_valid_layout_id, SettingsLayout, Size, CLASSIC_LAYOUT_ID,
    ISLAND_LAYOUT_ID,
};

const BOUNDS_FILE_NAME: &str = "settings-window.json";
pub(super) const BOUNDS_VERSION: u32 = 2;
pub(super) const MAX_LAYOUT_SIZES: usize = 16;

const GRAB_WIDTH: i32 = 120;
const GRAB_HEIGHT: i32 = 24;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub(super) struct LayoutSizes(BTreeMap<String, Size>);

impl LayoutSizes {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    #[cfg(test)]
    pub(super) fn len(&self) -> usize {
        self.0.len()
    }

    pub(super) fn get(&self, layout: &SettingsLayout) -> Option<Size> {
        self.0.get(layout.as_str()).copied()
    }

    pub(super) fn set(&mut self, layout: &SettingsLayout, size: Size) {
        if !size.is_valid() {
            return;
        }
        self.0.insert(layout.as_str().to_string(), size);
        self.trim();
    }

    pub(super) fn repaired_for_min(mut self, min: Size) -> Self {
        for size in self.0.values_mut() {
            size.width = size.width.max(min.width);
            size.height = size.height.max(min.height);
        }
        self
    }

    fn sanitized(self) -> Self {
        let mut next = Self(
            self.0
                .into_iter()
                .filter(|(key, size)| is_valid_layout_id(key) && size.is_valid())
                .collect(),
        );
        next.trim();
        next
    }

    fn trim(&mut self) {
        while self.0.len() > MAX_LAYOUT_SIZES {
            let victim = self
                .0
                .keys()
                .find(|key| key.as_str() != CLASSIC_LAYOUT_ID && key.as_str() != ISLAND_LAYOUT_ID)
                .cloned();
            match victim {
                Some(key) => {
                    self.0.remove(&key);
                }
                None => break,
            }
        }
    }
}

fn deserialize_optional_layout<'de, D: Deserializer<'de>>(
    deserializer: D,
) -> Result<Option<SettingsLayout>, D::Error> {
    let raw = Option::<String>::deserialize(deserializer)?;
    Ok(raw.and_then(|value| SettingsLayout::parse(&value)))
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(super) struct SavedBounds {
    #[serde(default)]
    pub version: u32,
    pub x: i32,
    pub y: i32,
    pub width: f64,
    pub height: f64,
    #[serde(default)]
    pub maximized: bool,
    #[serde(
        default,
        skip_serializing_if = "Option::is_none",
        deserialize_with = "deserialize_optional_layout"
    )]
    pub layout: Option<SettingsLayout>,
    #[serde(default, skip_serializing_if = "LayoutSizes::is_empty")]
    pub sizes: LayoutSizes,
}

impl SavedBounds {
    #[cfg(test)]
    pub(super) fn size_for(&self, layout: &SettingsLayout) -> Option<Size> {
        self.sizes.get(layout)
    }
}

pub(crate) type WorkArea = (i32, i32, u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScreenMetrics {
    pub work_area: WorkArea,
    pub scale: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct InitialPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub logical_x: f64,
    pub logical_y: f64,
    pub logical_width: f64,
    pub logical_height: f64,
}

fn safe_scale(scale: f64) -> f64 {
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

pub(super) fn normalize_work_area(raw: WorkArea, scale: f64, use_points: bool) -> (WorkArea, f64) {
    let scale = safe_scale(scale);
    if !use_points {
        return (raw, scale);
    }
    let (x, y, width, height) = raw;
    (
        (
            (f64::from(x) / scale).round() as i32,
            (f64::from(y) / scale).round() as i32,
            (f64::from(width) / scale).round().max(1.0) as u32,
            (f64::from(height) / scale).round().max(1.0) as u32,
        ),
        1.0,
    )
}

pub(super) fn normalize_window_position(x: i32, y: i32, scale: f64, use_points: bool) -> (i32, i32) {
    if !use_points {
        return (x, y);
    }
    let scale = safe_scale(scale);
    (
        (f64::from(x) / scale).round() as i32,
        (f64::from(y) / scale).round() as i32,
    )
}

pub(super) fn logical_size_from_physical(width: u32, height: u32, scale: f64) -> Option<Size> {
    if width == 0 || height == 0 || !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let candidate = Size {
        width: f64::from(width) / scale,
        height: f64::from(height) / scale,
    };
    candidate.is_valid().then_some(candidate)
}

#[cfg(any(windows, test))]
pub(crate) fn frame_insets(outer: (i32, i32), inner: (i32, i32)) -> (i32, i32) {
    if outer.0 <= 0 || outer.1 <= 0 || inner.0 <= 0 || inner.1 <= 0 {
        return (0, 0);
    }
    ((outer.0 - inner.0).max(0), (outer.1 - inner.1).max(0))
}

#[cfg(any(windows, test))]
pub(crate) fn outer_rect_for_inner(
    (x, y, inner_width, inner_height): (i32, i32, i32, i32),
    insets: (i32, i32),
) -> (i32, i32, i32, i32) {
    let width = inner_width.max(1).saturating_add(insets.0.max(0));
    let height = inner_height.max(1).saturating_add(insets.1.max(0));
    (x, y, width, height)
}

#[cfg(any(windows, test))]
pub(crate) fn win32_settled_rect(
    target_inner: (i32, i32, i32, i32),
    actual_outer: Option<(i32, i32, i32, i32)>,
    settled_insets: (i32, i32),
) -> Option<(i32, i32, i32, i32)> {
    let desired = outer_rect_for_inner(target_inner, settled_insets);
    if actual_outer == Some(desired) {
        None
    } else {
        Some(desired)
    }
}

#[cfg(any(windows, test))]
pub(crate) fn plan_win32_resize_target(
    current: (i32, i32, i32, i32),
    insets: (i32, i32),
    wanted: Size,
    min: Size,
    screen_margin: f64,
    monitor: Option<ScreenMetrics>,
    fallback_scale: f64,
) -> (i32, i32, i32, i32) {
    match monitor {
        Some(monitor) => {
            let scale = safe_scale(monitor.scale);
            let work = monitor.work_area;
            let usable_w = f64::from(work.2) / scale;
            let usable_h = f64::from(work.3) / scale;
            let logical_w = wanted.width.min(usable_w - screen_margin * 2.0).max(min.width);
            let logical_h = wanted.height.min(usable_h - screen_margin * 2.0).max(min.height);
            let inner_w = (logical_w * scale).round().max(1.0) as i32;
            let inner_h = (logical_h * scale).round().max(1.0) as i32;
            let (_, _, width, height) = outer_rect_for_inner((0, 0, inner_w, inner_h), insets);
            let right = work
                .0
                .saturating_add(i32::try_from(work.2).unwrap_or(i32::MAX));
            let bottom = work
                .1
                .saturating_add(i32::try_from(work.3).unwrap_or(i32::MAX));
            let x = current.0.min(right.saturating_sub(width)).max(work.0);
            let y = current.1.min(bottom.saturating_sub(height)).max(work.1);
            (x, y, width, height)
        }
        None => {
            let scale = safe_scale(fallback_scale);
            let inner_w = (wanted.width.max(min.width) * scale).round().max(1.0) as i32;
            let inner_h = (wanted.height.max(min.height) * scale).round().max(1.0) as i32;
            outer_rect_for_inner((current.0, current.1, inner_w, inner_h), insets)
        }
    }
}

pub(super) fn match_screen(bounds: &SavedBounds, screens: &[ScreenMetrics], use_points: bool) -> Option<usize> {
    screens
        .iter()
        .position(|screen| {
            let (area, scale) = normalize_work_area(screen.work_area, screen.scale, use_points);
            let center_x = bounds
                .x
                .saturating_add((bounds.width * scale / 2.0).round() as i32);
            let center_y = bounds
                .y
                .saturating_add((bounds.height * scale / 2.0).round() as i32);
            point_in_area(center_x, center_y, area)
        })
        .or_else(|| {
            screens.iter().position(|screen| {
                let (area, _) = normalize_work_area(screen.work_area, screen.scale, use_points);
                title_bar_on_screen(bounds.x, bounds.y, &[area])
            })
        })
}

pub(super) fn plan_initial_placement(
    saved_xy: Option<(i32, i32)>,
    size: Size,
    screen: ScreenMetrics,
    use_points: bool,
) -> InitialPlacement {
    let (work_area, coord_scale) = normalize_work_area(screen.work_area, screen.scale, use_points);
    let width = (size.width * coord_scale).round().max(1.0) as i32;
    let height = (size.height * coord_scale).round().max(1.0) as i32;
    let (x, y) = match saved_xy {
        Some((saved_x, saved_y)) => clamp_position(saved_x, saved_y, width, height, work_area),
        None => {
            let offset = |available: u32, length: f64| {
                ((f64::from(available) - length * coord_scale) / 2.0).max(0.0) as i32
            };
            (
                work_area.0 + offset(work_area.2, size.width),
                work_area.1 + offset(work_area.3, size.height),
            )
        }
    };
    InitialPlacement {
        x,
        y,
        width,
        height,
        logical_x: f64::from(x) / coord_scale,
        logical_y: f64::from(y) / coord_scale,
        logical_width: size.width.max(1.0),
        logical_height: size.height.max(1.0),
    }
}

pub(super) fn load(app: &AppHandle) -> Option<SavedBounds> {
    let path = crate::home_dir::fuyu_home(app.path())
        .ok()?
        .join(BOUNDS_FILE_NAME);
    parse(&fs::read_to_string(path).ok()?)
}

pub(super) fn parse(raw: &str) -> Option<SavedBounds> {
    let mut bounds: SavedBounds = serde_json::from_str(raw).ok()?;
    let size = Size {
        width: bounds.width,
        height: bounds.height,
    };
    if !size.is_valid() {
        return None;
    }
    bounds.sizes = bounds.sizes.sanitized();
    if bounds.version < BOUNDS_VERSION && bounds.sizes.is_empty() && !is_legacy_default(size) {
        let layout = bounds.layout.clone().unwrap_or_default();
        bounds.sizes.set(&layout, size);
    }
    Some(bounds)
}

pub(super) fn write(app: &AppHandle, bounds: &SavedBounds) {
    let Ok(directory) = crate::home_dir::fuyu_home(app.path()) else {
        return;
    };
    let Ok(json) = serde_json::to_string(bounds) else {
        return;
    };
    if fs::create_dir_all(&directory).is_ok() {
        let _ = crate::fs_write::replace_file(&directory.join(BOUNDS_FILE_NAME), json.as_bytes());
    }
}

pub(super) fn screen_of<'a>(bounds: &SavedBounds, monitors: &'a [Monitor]) -> Option<&'a Monitor> {
    let screens: Vec<ScreenMetrics> = monitors
        .iter()
        .map(|monitor| ScreenMetrics {
            work_area: work_area_tuple(monitor),
            scale: monitor.scale_factor(),
        })
        .collect();
    match_screen(bounds, &screens, cfg!(target_os = "macos")).and_then(|index| monitors.get(index))
}

pub(crate) fn work_area_tuple(monitor: &Monitor) -> WorkArea {
    let area = monitor.work_area();
    (
        area.position.x,
        area.position.y,
        area.size.width,
        area.size.height,
    )
}

pub(super) fn clamp_position(
    x: i32,
    y: i32,
    phys_width: i32,
    phys_height: i32,
    (left, top, width, height): WorkArea,
) -> (i32, i32) {
    let area_w = i32::try_from(width).unwrap_or(i32::MAX);
    let area_h = i32::try_from(height).unwrap_or(i32::MAX);
    let max_x = left.saturating_add(area_w.saturating_sub(phys_width.max(1)).max(0));
    let max_y = top.saturating_add(area_h.saturating_sub(phys_height.max(1)).max(0));
    (x.clamp(left, max_x), y.clamp(top, max_y))
}

fn point_in_area(x: i32, y: i32, (left, top, width, height): WorkArea) -> bool {
    let right = left.saturating_add(i32::try_from(width).unwrap_or(i32::MAX));
    let bottom = top.saturating_add(i32::try_from(height).unwrap_or(i32::MAX));
    x >= left && x < right && y >= top && y < bottom
}

pub(super) fn title_bar_on_screen(x: i32, y: i32, areas: &[WorkArea]) -> bool {
    areas.iter().any(|&(left, top, width, height)| {
        let right = left.saturating_add(i32::try_from(width).unwrap_or(i32::MAX));
        let bottom = top.saturating_add(i32::try_from(height).unwrap_or(i32::MAX));
        x >= left
            && y >= top
            && x.saturating_add(GRAB_WIDTH) <= right
            && y.saturating_add(GRAB_HEIGHT) <= bottom
    })
}
