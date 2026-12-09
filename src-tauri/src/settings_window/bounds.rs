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
    monitors
        .iter()
        .find(|monitor| {
            let area = work_area_tuple(monitor);
            let scale = monitor.scale_factor();
            let center_x = bounds
                .x
                .saturating_add((bounds.width * scale / 2.0).round() as i32);
            let center_y = bounds
                .y
                .saturating_add((bounds.height * scale / 2.0).round() as i32);
            point_in_area(center_x, center_y, area)
        })
        .or_else(|| {
            monitors.iter().find(|monitor| {
                title_bar_on_screen(bounds.x, bounds.y, &[work_area_tuple(monitor)])
            })
        })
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
