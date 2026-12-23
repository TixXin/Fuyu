const EDGE_TOLERANCE: f64 = 1.0;
const WORK_AREA_TOLERANCE: f64 = 12.0;
const MIN_WINDOW_SIDE: f64 = 2.0;
const MAX_CHROME_HEIGHT: f64 = 160.0;
const MAX_CHROME_HEIGHT_RATIO: f64 = 0.25;
const MAGNIFIER_CLASS_PREFIX: &str = "Window_Magpie_";
const STORE_APP_CLASS: &str = "ApplicationFrameWindow";

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WorkDisplay {
    pub display: Area,
    pub work: Area,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IntRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Win32FullscreenCandidate<'a> {
    pub pid: u32,
    pub own_pid: u32,
    pub visible: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub cloaked: bool,
    pub has_caption: bool,
    pub has_thick_frame: bool,
    pub tool_or_overlay_ex_style: bool,
    pub is_never_fullscreen: bool,
    pub class_name: &'a str,
    pub window_rect: Option<IntRect>,
    pub monitor_rect: Option<IntRect>,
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

fn best_work_display_index(area: Area, screens: &[WorkDisplay]) -> Option<usize> {
    let mut best: Option<(usize, f64)> = None;
    for (index, screen) in screens.iter().enumerate() {
        let overlap = area.intersection_area(screen.display);
        if overlap > 0.0 && best.is_none_or(|(_, best_area)| overlap > best_area) {
            best = Some((index, overlap));
        }
    }
    best.map(|(index, _)| index)
}

pub fn ns_visible_to_cg_area(
    visible_x: f64,
    visible_y: f64,
    visible_width: f64,
    visible_height: f64,
    main_display_height: f64,
) -> Area {
    Area {
        x: visible_x,
        y: main_display_height - (visible_y + visible_height),
        width: visible_width,
        height: visible_height,
    }
}

pub fn fills_work_area(window: Area, screen: WorkDisplay) -> bool {
    if screen.work.width <= 0.0 || screen.work.height <= 0.0 {
        return false;
    }
    if covers(window, screen.display) && !covers(screen.work, screen.display) {
        return false;
    }
    let win_right = window.x + window.width;
    let win_bottom = window.y + window.height;
    let work_right = screen.work.x + screen.work.width;
    let work_bottom = screen.work.y + screen.work.height;
    let disp_right = screen.display.x + screen.display.width;
    let disp_bottom = screen.display.y + screen.display.height;
    window.x <= screen.work.x + WORK_AREA_TOLERANCE
        && window.y <= screen.work.y + WORK_AREA_TOLERANCE
        && win_right >= work_right - WORK_AREA_TOLERANCE
        && win_bottom >= work_bottom - WORK_AREA_TOLERANCE
        && window.x >= screen.display.x - WORK_AREA_TOLERANCE
        && window.y >= screen.display.y - WORK_AREA_TOLERANCE
        && win_right <= disp_right + WORK_AREA_TOLERANCE
        && win_bottom <= disp_bottom + WORK_AREA_TOLERANCE
}

fn has_horizontal_overlap(a: Area, b: Area) -> bool {
    (a.x + a.width).min(b.x + b.width) - a.x.max(b.x) > 0.0
}

fn is_maximized_chrome_strip(strip: Area, strip_screen: WorkDisplay, content: Area) -> bool {
    if !is_chrome_strip(strip, strip_screen.display) || !has_horizontal_overlap(strip, content) {
        return false;
    }
    let near = |a: f64, b: f64| (a - b).abs() <= WORK_AREA_TOLERANCE;
    let strip_bottom = strip.y + strip.height;
    near(strip.y, strip_screen.display.y)
        || near(strip_bottom, strip_screen.display.y)
        || near(strip.y, strip_screen.work.y)
        || near(strip.y, content.y)
        || near(strip_bottom, content.y)
}

pub fn front_window_is_maximized(
    windows: &[WindowInfo],
    frontmost_pid: i64,
    screens: &[WorkDisplay],
) -> bool {
    let owned: Vec<(WindowInfo, usize)> = windows
        .iter()
        .copied()
        .filter(|window| window.pid == frontmost_pid && is_visible(*window))
        .filter_map(|window| Some((window, best_work_display_index(window.bounds, screens)?)))
        .collect();
    let Some(&(first, first_display)) = owned.first() else {
        return false;
    };
    let (bounds, display_index) = if is_chrome_strip(first.bounds, screens[first_display].display) {
        owned
            .iter()
            .skip(1)
            .find(|&&(candidate, index)| {
                !is_chrome_strip(candidate.bounds, screens[index].display)
                    && if index == first_display {
                        is_maximized_chrome_strip(first.bounds, screens[first_display], candidate.bounds)
                    } else {
                        is_titlebar_above(first.bounds, screens[index].display)
                    }
            })
            .map_or((first.bounds, first_display), |&(content, index)| (content.bounds, index))
    } else {
        (first.bounds, first_display)
    };
    fills_work_area(bounds, screens[display_index])
}

pub fn is_win32_desktop_or_shell_class(class_name: &str) -> bool {
    matches!(
        class_name,
        "Progman"
            | "WorkerW"
            | "Shell_TrayWnd"
            | "Shell_SecondaryTrayWnd"
            | "MultitaskingViewFrame"
            | "TaskSwitcherWnd"
            | "XamlExplorerHostIslandWindow"
            | "ForegroundStaging"
            | "NotifyIconOverflowWindow"
            | "TopLevelWindowForOverflowXamlIsland"
            | "Shell_InputSwitchTopLevelWindow"
            | "Xaml_WindowedPopupClass"
            | "#32768"
            | "tooltips_class32"
            | "SysShadow"
            | "Windows.UI.Core.CoreWindow"
    )
}

pub fn rect_covers_monitor(window: IntRect, monitor: IntRect) -> bool {
    monitor.right > monitor.left
        && monitor.bottom > monitor.top
        && window.left <= monitor.left
        && window.top <= monitor.top
        && window.right >= monitor.right
        && window.bottom >= monitor.bottom
}

pub fn win32_covers_monitor(candidate: Win32FullscreenCandidate<'_>) -> bool {
    candidate.window_rect.zip(candidate.monitor_rect).is_some_and(|(window, monitor)| rect_covers_monitor(window, monitor))
}

fn fills_the_screen_as_maximized(candidate: Win32FullscreenCandidate<'_>) -> bool {
    candidate.is_never_fullscreen && win32_covers_monitor(candidate)
}

fn is_shown_program_window(candidate: Win32FullscreenCandidate<'_>) -> bool {
    candidate.pid != 0
        && candidate.pid != candidate.own_pid
        && candidate.visible
        && !candidate.minimized
        && !candidate.cloaked
        && !is_win32_desktop_or_shell_class(candidate.class_name)
}

pub fn is_win32_fullscreen_window(candidate: Win32FullscreenCandidate<'_>) -> bool {
    if !is_shown_program_window(candidate) || candidate.tool_or_overlay_ex_style || candidate.is_never_fullscreen {
        return false;
    }
    let (Some(window), Some(monitor)) = (candidate.window_rect, candidate.monitor_rect) else {
        return false;
    };
    if !rect_covers_monitor(window, monitor) {
        return false;
    }
    !candidate.has_thick_frame && (!candidate.has_caption || (!candidate.maximized && window.top < monitor.top))
}

pub fn is_win32_maximized_window(candidate: Win32FullscreenCandidate<'_>) -> bool {
    is_shown_program_window(candidate)
        && (fills_the_screen_as_maximized(candidate)
            || (candidate.maximized && candidate.has_thick_frame && candidate.class_name != STORE_APP_CLASS))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cover {
    Nothing,
    Filled,
    Fullscreen,
    Layer,
}

pub fn win32_cover(candidate: Win32FullscreenCandidate<'_>) -> Cover {
    let is_shown_program = is_shown_program_window(candidate);
    if !is_shown_program || !win32_covers_monitor(candidate) {
        Cover::Nothing
    } else if candidate.class_name.starts_with(MAGNIFIER_CLASS_PREFIX) {
        Cover::Layer
    } else if is_win32_fullscreen_window(candidate) {
        Cover::Fullscreen
    } else if candidate.maximized || candidate.tool_or_overlay_ex_style || candidate.is_never_fullscreen {
        Cover::Nothing
    } else {
        Cover::Filled
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    Nothing,
    Maximized,
    Bare,
    Fullscreen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OnScreen {
    pub monitor: IntRect,
    pub fill: Fill,
}

fn is_maximized_over_the_taskbar(candidate: Win32FullscreenCandidate<'_>) -> bool {
    is_win32_maximized_window(candidate)
        && win32_covers_monitor(candidate)
        && (!candidate.has_caption || candidate.is_never_fullscreen)
}

pub fn win32_fill(candidate: Win32FullscreenCandidate<'_>) -> Fill {
    if !is_shown_program_window(candidate) {
        return Fill::Nothing;
    }
    if is_maximized_over_the_taskbar(candidate) {
        return Fill::Bare;
    }
    let is_layer = candidate.class_name.starts_with(MAGNIFIER_CLASS_PREFIX);
    let is_overlay = candidate.tool_or_overlay_ex_style && !is_layer;
    if fills_the_screen_itself(candidate) && !is_overlay {
        Fill::Fullscreen
    } else if candidate.maximized {
        Fill::Maximized
    } else {
        Fill::Nothing
    }
}

fn fills_the_screen_itself(candidate: Win32FullscreenCandidate<'_>) -> bool {
    is_shown_program_window(candidate) && win32_covers_monitor(candidate) && !is_win32_maximized_window(candidate)
}

fn is_only_a_maximized_window(windows: &[OnScreen]) -> bool {
    let has = |fill| windows.iter().any(|window| window.fill == fill);
    has(Fill::Bare) && !has(Fill::Fullscreen)
}

pub fn is_taskbar_covered(monitor: IntRect, front_to_back: &[OnScreen]) -> bool {
    front_to_back
        .iter()
        .find(|window| window.monitor == monitor && window.fill != Fill::Nothing)
        .is_some_and(|window| window.fill != Fill::Maximized)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FullscreenReport {
    Nothing,
    Busy,
    Exclusive,
    Presenting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrontWindow {
    pub program: Option<u32>,
    pub on_island_monitor: bool,
    pub fullscreen: bool,
    pub is_maximized: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StackedWindow {
    pub process: u32,
    pub on_island_monitor: bool,
    pub is_ordinary: bool,
    pub is_floating: bool,
    pub cover: Cover,
}

pub fn reports_a_fullscreen_app(
    report: FullscreenReport,
    front: Win32FullscreenCandidate<'_>,
    is_covered_elsewhere: impl FnOnce() -> bool,
    windows: impl FnOnce() -> Vec<OnScreen>,
) -> bool {
    match report {
        FullscreenReport::Nothing => false,
        FullscreenReport::Busy
            if is_win32_maximized_window(front) && (!front.has_caption || fills_the_screen_as_maximized(front)) =>
        {
            is_covered_elsewhere()
        }
        FullscreenReport::Busy if !fills_the_screen_itself(front) => !is_only_a_maximized_window(&windows()),
        _ => true,
    }
}

impl FrontWindow {
    pub fn decides_alone(&self, report: FullscreenReport) -> Option<bool> {
        if self.is_maximized && report != FullscreenReport::Exclusive {
            return self.on_island_monitor.then_some(false);
        }
        self.fullscreen.then_some(self.on_island_monitor)
    }
}

pub fn fullscreen_on_island_monitor(front: FrontWindow, report: FullscreenReport, windows: &[StackedWindow]) -> bool {
    if let Some(is_covered) = front.decides_alone(report) {
        return is_covered;
    }
    let any = |matches: &dyn Fn(&StackedWindow) -> bool| windows.iter().any(matches);
    let has_fullscreen_of = |process| {
        any(&|window| window.on_island_monitor && window.cover == Cover::Fullscreen && window.process == process)
    };
    if let Some(program) = front.program.filter(|_| front.on_island_monitor) {
        let is_elsewhere = any(&|window| {
            !window.on_island_monitor && matches!(window.cover, Cover::Fullscreen | Cover::Filled)
        });
        let is_magnified = report == FullscreenReport::Busy
            && any(&|window| window.on_island_monitor && window.cover == Cover::Layer)
            && !any(&|window| window.on_island_monitor && window.cover == Cover::Fullscreen);
        let is_front_reported = report == FullscreenReport::Exclusive || is_magnified;
        if has_fullscreen_of(program) || (is_front_reported && !is_elsewhere) {
            return true;
        }
    }
    windows
        .iter()
        .filter(|window| window.on_island_monitor && window.is_ordinary)
        .find(|window| !window.is_floating || window.cover == Cover::Fullscreen)
        .is_some_and(|window| window.cover == Cover::Fullscreen || has_fullscreen_of(window.process))
}

#[cfg(test)]
#[path = "fullscreen_match_tests.rs"]
mod tests;
