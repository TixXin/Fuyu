const EDGE_TOLERANCE: f64 = 1.0;
const MIN_WINDOW_SIDE: f64 = 2.0;
const MAX_CHROME_HEIGHT: f64 = 160.0;
const MAX_CHROME_HEIGHT_RATIO: f64 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    pub fn intersection_area(&self, other: Area) -> f64 {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        (right - left).max(0.0) * (bottom - top).max(0.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WindowInfo {
    pub pid: i64,
    pub bounds: Area,
    pub alpha: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DisplayInfo {
    pub area: Area,
    pub fullscreen_space: bool,
}

pub fn covers(window: Area, display: Area) -> bool {
    let close = |a: f64, b: f64| (a - b).abs() <= EDGE_TOLERANCE;
    close(window.x, display.x)
        && close(window.y, display.y)
        && close(window.width, display.width)
        && close(window.height, display.height)
}

pub fn display_is_fullscreen_space(states: &[(String, bool)], display_id: Option<&str>) -> bool {
    display_id
        .and_then(|name| states.iter().find(|(entry, _)| entry == name).map(|(_, full)| *full))
        .or_else(|| (states.len() == 1).then(|| states[0].1))
        .unwrap_or(false)
}

fn best_display_index(area: Area, displays: &[DisplayInfo]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, display) in displays.iter().enumerate() {
        let overlap = area.intersection_area(display.area);
        if overlap > 0.0 && best.is_none_or(|(_, area)| overlap > area) {
            best = Some((index, overlap));
        }
    }
    best.map(|(index, _)| index)
}

fn is_visible(window: WindowInfo) -> bool {
    window.alpha > 0.0 && window.bounds.width >= MIN_WINDOW_SIDE && window.bounds.height >= MIN_WINDOW_SIDE
}

fn is_chrome_strip(window: Area, display: Area) -> bool {
    window.height <= MAX_CHROME_HEIGHT && window.height < display.height * MAX_CHROME_HEIGHT_RATIO
}

fn is_titlebar_above(strip: Area, display: Area) -> bool {
    let horizontal_overlap =
        (strip.x + strip.width).min(display.x + display.width) - strip.x.max(display.x);
    strip.height <= MAX_CHROME_HEIGHT
        && (strip.y + strip.height - display.y).abs() <= EDGE_TOLERANCE
        && horizontal_overlap > 0.0
}

fn pick_front_entry(windows: &[WindowInfo], displays: &[DisplayInfo]) -> Option<(Area, usize)> {
    let visible: Vec<(WindowInfo, usize)> = windows
        .iter()
        .copied()
        .filter(|window| is_visible(*window))
        .filter_map(|window| Some((window, best_display_index(window.bounds, displays)?)))
        .collect();
    let &(first, first_display) = visible.first()?;
    if is_chrome_strip(first.bounds, displays[first_display].area) {
        if let Some(&(content, content_display)) = visible.iter().skip(1).find(|&&(candidate, display_index)| {
            candidate.pid == first.pid
                && !is_chrome_strip(candidate.bounds, displays[display_index].area)
                && (display_index == first_display
                    || is_titlebar_above(first.bounds, displays[display_index].area))
        }) {
            return Some((content.bounds, content_display));
        }
    }
    Some((first.bounds, first_display))
}

pub fn pick_front_window(windows: &[WindowInfo], displays: &[DisplayInfo]) -> Option<Area> {
    if displays.is_empty() {
        return windows.iter().copied().find(|window| is_visible(*window)).map(|window| window.bounds);
    }
    pick_front_entry(windows, displays).map(|(bounds, _)| bounds)
}

pub fn display_of_front(windows: &[WindowInfo], displays: &[DisplayInfo]) -> Option<Area> {
    pick_front_entry(windows, displays).map(|(_, index)| displays[index].area)
}

pub fn fullscreen_display(windows: &[WindowInfo], displays: &[DisplayInfo]) -> Option<Area> {
    let (window, display_index) = pick_front_entry(windows, displays)?;
    let display = displays[display_index];
    (display.fullscreen_space || covers(window, display.area)).then_some(display.area)
}

#[cfg(test)]
mod tests {
    use super::{
        covers, display_is_fullscreen_space, display_of_front, fullscreen_display, pick_front_window, Area,
        DisplayInfo, WindowInfo,
    };

    fn win(pid: i64, x: f64, y: f64, width: f64, height: f64) -> WindowInfo {
        WindowInfo { pid, bounds: Area { x, y, width, height }, alpha: 1.0 }
    }

    #[test]
    fn a_window_covers_a_display_only_when_its_edges_match() {
        let display = Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 };
        assert!(covers(Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 }, display));
        assert!(covers(Area { x: 0.5, y: 0.0, width: 1709.5, height: 1107.0 }, display));
        assert!(!covers(Area { x: 0.0, y: 33.0, width: 1710.0, height: 1074.0 }, display));
        let right = Area { x: 1710.0, y: 0.0, width: 1920.0, height: 1080.0 };
        assert!(!covers(Area { x: 0.0, y: 0.0, width: 1710.0, height: 1107.0 }, right));
        assert!(right.contains(2000.0, 10.0) && !right.contains(100.0, 10.0));
    }

    #[test]
    fn external_native_fullscreen_skips_hidden_and_revealed_titlebar_windows() {
        let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
        let displays = [DisplayInfo { area: external, fullscreen_space: true }];

        let hidden_titlebar = [
            win(500, 0.0, -32.0, 3008.0, 32.0),
            win(500, 0.0, 0.0, 3008.0, 1692.0),
        ];
        assert_eq!(pick_front_window(&hidden_titlebar, &displays), Some(external));
        assert_eq!(display_of_front(&hidden_titlebar, &displays), Some(external));
        assert_eq!(fullscreen_display(&hidden_titlebar, &displays), Some(external));

        let revealed_titlebar = [
            win(500, 0.0, 24.0, 3008.0, 32.0),
            win(500, 0.0, 0.0, 3008.0, 1692.0),
        ];
        assert_eq!(pick_front_window(&revealed_titlebar, &displays), Some(external));
        assert_eq!(fullscreen_display(&revealed_titlebar, &displays), Some(external));
    }

    #[test]
    fn hidden_titlebar_intruding_into_display_above_still_detects_fullscreen_below() {
        let upper = Area { x: 0.0, y: -1440.0, width: 2560.0, height: 1440.0 };
        let lower = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
        let displays = [
            DisplayInfo { area: upper, fullscreen_space: false },
            DisplayInfo { area: lower, fullscreen_space: true },
        ];
        let windows = [
            win(500, 0.0, -32.0, 3008.0, 32.0),
            win(500, 0.0, 0.0, 3008.0, 1692.0),
        ];
        assert_eq!(pick_front_window(&windows, &displays), Some(lower));
        assert_eq!(fullscreen_display(&windows, &displays), Some(lower));
    }

    #[test]
    fn notched_builtin_display_distinguishes_native_fullscreen_from_zoomed_window() {
        let builtin = Area { x: 0.0, y: 0.0, width: 1512.0, height: 982.0 };
        let below_notch = Area { x: 0.0, y: 38.0, width: 1512.0, height: 944.0 };

        let fullscreen_displays = [DisplayInfo { area: builtin, fullscreen_space: true }];
        let fullscreen_windows = [
            win(600, 0.0, -32.0, 1512.0, 32.0),
            WindowInfo { pid: 600, bounds: below_notch, alpha: 1.0 },
        ];
        assert_eq!(fullscreen_display(&fullscreen_windows, &fullscreen_displays), Some(builtin));

        let desktop_displays = [DisplayInfo { area: builtin, fullscreen_space: false }];
        let zoomed_windows = [WindowInfo { pid: 600, bounds: below_notch, alpha: 1.0 }];
        assert_eq!(fullscreen_display(&zoomed_windows, &desktop_displays), None);
    }

    #[test]
    fn borderless_fullscreen_on_regular_space_is_detected_while_zoomed_external_is_not() {
        let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
        let displays = [DisplayInfo { area: external, fullscreen_space: false }];

        let borderless = [win(700, 0.0, 0.0, 3008.0, 1692.0)];
        assert_eq!(fullscreen_display(&borderless, &displays), Some(external));

        let zoomed = [win(700, 0.0, 30.0, 3008.0, 1662.0)];
        assert_eq!(fullscreen_display(&zoomed, &displays), None);
    }

    #[test]
    fn normal_window_in_front_does_not_pick_same_app_fullscreen_on_other_display() {
        let main = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
        let side = Area { x: -2560.0, y: 0.0, width: 2560.0, height: 1440.0 };
        let displays = [
            DisplayInfo { area: main, fullscreen_space: false },
            DisplayInfo { area: side, fullscreen_space: true },
        ];
        let windows = [
            win(800, 200.0, 120.0, 1200.0, 800.0),
            win(800, -2560.0, 0.0, 2560.0, 1440.0),
        ];
        assert_eq!(
            pick_front_window(&windows, &displays),
            Some(Area { x: 200.0, y: 120.0, width: 1200.0, height: 800.0 })
        );
        assert_eq!(fullscreen_display(&windows, &displays), None);
    }

    #[test]
    fn transparent_and_tiny_sentinel_windows_are_skipped() {
        let external = Area { x: 0.0, y: 0.0, width: 3008.0, height: 1692.0 };
        let displays = [DisplayInfo { area: external, fullscreen_space: false }];
        let windows = [
            WindowInfo { pid: 100, bounds: Area { x: 100.0, y: 100.0, width: 400.0, height: 300.0 }, alpha: 0.0 },
            win(101, 10.0, 10.0, 1.0, 1.0),
            win(500, 0.0, 0.0, 3008.0, 1692.0),
        ];
        assert_eq!(fullscreen_display(&windows, &displays), Some(external));
    }

    #[test]
    fn display_space_lookup_matches_by_id_or_single_shared_space() {
        let multi = vec![("A".to_string(), false), ("B".to_string(), true)];
        assert!(!display_is_fullscreen_space(&multi, Some("A")));
        assert!(display_is_fullscreen_space(&multi, Some("B")));
        assert!(!display_is_fullscreen_space(&multi, Some("C")));
        assert!(!display_is_fullscreen_space(&multi, None));

        let shared = vec![("Main".to_string(), true)];
        assert!(display_is_fullscreen_space(&shared, Some("UUID-1")));
        assert!(display_is_fullscreen_space(&shared, None));
        assert!(!display_is_fullscreen_space(&[], Some("A")));
    }
}
