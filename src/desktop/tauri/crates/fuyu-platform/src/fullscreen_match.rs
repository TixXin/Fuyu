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

fn distance_squared_to_area(x: f64, y: f64, area: Area) -> f64 {
    let dx = if x < area.x {
        area.x - x
    } else if x > area.x + area.width {
        x - (area.x + area.width)
    } else {
        0.0
    };
    let dy = if y < area.y {
        area.y - y
    } else if y > area.y + area.height {
        y - (area.y + area.height)
    } else {
        0.0
    };
    dx * dx + dy * dy
}

pub fn display_for_area(area: Area, displays: &[Area]) -> Option<Area> {
    let mut best_overlap: Option<(Area, f64)> = None;
    for &display in displays {
        let overlap = area.intersection_area(display);
        if overlap > 0.0 && best_overlap.is_none_or(|(_, best)| overlap > best) {
            best_overlap = Some((display, overlap));
        }
    }
    if let Some((display, _)) = best_overlap {
        return Some(display);
    }
    let center_x = area.x + area.width / 2.0;
    let center_y = area.y + area.height / 2.0;
    if let Some(containing) = displays.iter().copied().find(|display| display.contains(center_x, center_y)) {
        return Some(containing);
    }
    let mut nearest: Option<(Area, f64)> = None;
    for &display in displays {
        let distance = distance_squared_to_area(center_x, center_y, display);
        if nearest.is_none_or(|(_, best)| distance < best) {
            nearest = Some((display, distance));
        }
    }
    nearest.map(|(display, _)| display)
}

pub fn area_shares_display(area: Area, target_display: Area, displays: &[Area]) -> bool {
    if let Some(owner) = display_for_area(area, displays) {
        covers(owner, target_display)
    } else {
        area.intersection_area(target_display) > 0.0
            || target_display.contains(area.x + area.width / 2.0, area.y + area.height / 2.0)
    }
}

#[cfg(test)]
#[path = "fullscreen_match_tests.rs"]
mod tests;
