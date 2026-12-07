use serde::{Deserialize, Serialize};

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

#[cfg_attr(not(windows), allow(dead_code))]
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

#[cfg_attr(not(windows), allow(dead_code))]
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

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn suspend_due(occluded_since_ms: Option<u64>, now_ms: u64, threshold_ms: u64) -> bool {
    occluded_since_ms.is_some_and(|since| now_ms.saturating_sub(since) >= threshold_ms)
}

#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn pick_monitor_index(
    preferred_key: Option<&str>,
    keys: &[String],
    primary_index: Option<usize>,
) -> Option<usize> {
    if keys.is_empty() {
        return None;
    }
    if let Some(found) = preferred_key
        .filter(|key| !key.trim().is_empty())
        .and_then(|target| keys.iter().position(|key| key == target))
    {
        return Some(found);
    }
    primary_index.filter(|&index| index < keys.len()).or(Some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hit_test_handles_dpi_scaling_and_negative_monitor_origins() {
        let rects = [
            WidgetRect { x: 100.0, y: 40.0, width: 320.0, height: 176.0 },
            WidgetRect { x: 100.0, y: 240.0, width: 208.0, height: 144.0 },
        ];
        assert!(point_in_widget_rects(0.0, 0.0, 1.5, &rects, 150.0, 60.0));
        assert!(point_in_widget_rects(0.0, 0.0, 1.5, &rects, 630.0, 324.0));
        assert!(!point_in_widget_rects(0.0, 0.0, 1.5, &rects, 10.0, 10.0));
        assert!(!point_in_widget_rects(0.0, 0.0, 1.5, &rects, 300.0, 345.0));
        assert!(point_in_widget_rects(-1920.0, 0.0, 1.0, &rects, -1800.0, 80.0));
        assert!(!point_in_widget_rects(-1920.0, 0.0, 1.0, &rects, -1910.0, 80.0));
    }

    #[test]
    fn hit_test_ignores_empty_or_invalid_rects() {
        let bad = [
            WidgetRect { x: 0.0, y: 0.0, width: 0.0, height: 100.0 },
            WidgetRect { x: f64::NAN, y: 0.0, width: 100.0, height: 100.0 },
        ];
        assert!(!point_in_widget_rects(0.0, 0.0, 1.0, &bad, 10.0, 10.0));
        assert!(!point_in_widget_rects(0.0, 0.0, 1.0, &[], 10.0, 10.0));
    }

    #[test]
    fn occlusion_detects_maximized_and_fullscreen_windows_only() {
        let work = (0, 0, 1920, 1040);
        assert!(rect_occludes_work_area((0, 0, 1920, 1040), work));
        assert!(rect_occludes_work_area((-8, -8, 1928, 1048), work));
        assert!(rect_occludes_work_area((10, 10, 1910, 1030), work));
        assert!(!rect_occludes_work_area((0, 0, 960, 1040), work));
        assert!(!rect_occludes_work_area((1920, 0, 3840, 1040), work));
    }

    #[test]
    fn suspend_due_respects_threshold() {
        assert!(!suspend_due(None, 60_000, 30_000));
        assert!(!suspend_due(Some(10_000), 39_999, 30_000));
        assert!(suspend_due(Some(10_000), 40_000, 30_000));
        assert!(!suspend_due(Some(50_000), 40_000, 30_000));
    }

    #[test]
    fn pick_monitor_index_prefers_saved_key_then_primary_then_first() {
        let keys = vec!["0,0:1920x1080".to_string(), "1920,0:2560x1440".to_string()];
        assert_eq!(pick_monitor_index(Some("1920,0:2560x1440"), &keys, Some(0)), Some(1));
        assert_eq!(pick_monitor_index(Some("missing"), &keys, Some(1)), Some(1));
        assert_eq!(pick_monitor_index(None, &keys, Some(0)), Some(0));
        assert_eq!(pick_monitor_index(None, &keys, None), Some(0));
        assert_eq!(pick_monitor_index(None, &[], Some(0)), None);
    }
}
