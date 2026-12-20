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
    pub(super) fn size_for(&self, layout: &SettingsLayout) -> Option<Size> {
        self.sizes.get(layout)
    }
}

pub(super) type WorkArea = (i32, i32, u32, u32);

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct ScreenMetrics {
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

pub(super) fn work_area_tuple(monitor: &Monitor) -> WorkArea {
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
