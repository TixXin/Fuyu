use std::cmp::Ordering;

use fuyu_system_capture::screen::{Display, Rect};
use fuyu_system_desktop::windows::{Bounds, Window};

pub const EDGE_TOLERANCE: f64 = 2.0;
pub const MIN_WINDOW_SIDE: i32 = 8;
pub const MIN_DISPLAY_SCALE: f64 = 0.1;
pub const MAX_DISPLAY_SCALE: f64 = 64.0;
const TITLE_SCAN_CHARS: usize = 16_384;

pub const PROTECTED_APPS: &[&str] = &[
    "fuyu",
    "loginwindow",
    "dock",
    "windowserver",
    "systemuiserver",
    "control center",
    "controlcenter",
    "notification center",
    "notificationcenter",
    "securityagent",
    "coreautha",
    "screensaverengine",
    "spotlight",
    "lockapp",
    "logonui",
    "consent",
    "credentialuibroker",
    "shellexperiencehost",
    "startmenuexperiencehost",
    "searchhost",
    "searchapp",
    "textinputhost",
];

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RectF {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl RectF {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    pub const fn from_bounds(bounds: Bounds) -> Self {
        Self::new(bounds.x as f64, bounds.y as f64, bounds.width as f64, bounds.height as f64)
    }

    pub const fn from_rect(rect: Rect) -> Self {
        Self::new(rect.x as f64, rect.y as f64, rect.width as f64, rect.height as f64)
    }

    pub fn to_bounds(self) -> Bounds {
        let clamp = |value: f64| {
            if value.is_finite() {
                value.round().clamp(f64::from(i32::MIN), f64::from(i32::MAX)) as i32
            } else {
                0
            }
        };
        Bounds {
            x: clamp(self.x),
            y: clamp(self.y),
            width: clamp(self.width).max(1),
            height: clamp(self.height).max(1),
        }
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    pub fn overlap(&self, other: &Self) -> f64 {
        let width = self.right().min(other.right()) - self.x.max(other.x);
        let height = self.bottom().min(other.bottom()) - self.y.max(other.y);
        if width > 0.0 && height > 0.0 {
            width * height
        } else {
            0.0
        }
    }

    pub fn center_distance(&self, other: &Self) -> f64 {
        let dx = (self.x + self.width / 2.0) - (other.x + other.width / 2.0);
        let dy = (self.y + self.height / 2.0) - (other.y + other.height / 2.0);
        dx.hypot(dy)
    }

    pub fn rounded(&self) -> Self {
        Self::new(self.x.round(), self.y.round(), self.width.round(), self.height.round())
    }

    pub fn same_as(&self, other: &Self) -> bool {
        (self.x - other.x).abs() <= EDGE_TOLERANCE
            && (self.y - other.y).abs() <= EDGE_TOLERANCE
            && (self.width - other.width).abs() <= EDGE_TOLERANCE
            && (self.height - other.height).abs() <= EDGE_TOLERANCE
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeDisplay {
    pub id: String,
    pub bounds: RectF,
    pub work: RectF,
    pub scale: f64,
    pub unit: f64,
    pub primary: bool,
    pub origin: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct LogicalDisplay {
    pub id: String,
    pub rect: RectF,
    pub work_area: RectF,
    pub scale: f64,
    pub primary: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapLayout {
    LeftHalf,
    RightHalf,
    TopHalf,
    BottomHalf,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    Maximize,
    Center,
}

impl SnapLayout {
    pub const ALL: [Self; 10] = [
        Self::LeftHalf,
        Self::RightHalf,
        Self::TopHalf,
        Self::BottomHalf,
        Self::TopLeft,
        Self::TopRight,
        Self::BottomLeft,
        Self::BottomRight,
        Self::Maximize,
        Self::Center,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LeftHalf => "left-half",
            Self::RightHalf => "right-half",
            Self::TopHalf => "top-half",
            Self::BottomHalf => "bottom-half",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
            Self::Maximize => "maximize",
            Self::Center => "center",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        Some(match value {
            "left-half" => Self::LeftHalf,
            "right-half" => Self::RightHalf,
            "top-half" => Self::TopHalf,
            "bottom-half" => Self::BottomHalf,
            "top-left" => Self::TopLeft,
            "top-right" => Self::TopRight,
            "bottom-left" => Self::BottomLeft,
            "bottom-right" => Self::BottomRight,
            "maximize" => Self::Maximize,
            "center" => Self::Center,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SnapCommand {
    Layout(SnapLayout),
    NextDisplay,
    PreviousDisplay,
}

impl SnapCommand {
    pub const ALL: [Self; 12] = [
        Self::Layout(SnapLayout::LeftHalf),
        Self::Layout(SnapLayout::RightHalf),
        Self::Layout(SnapLayout::TopHalf),
        Self::Layout(SnapLayout::BottomHalf),
        Self::Layout(SnapLayout::TopLeft),
        Self::Layout(SnapLayout::TopRight),
        Self::Layout(SnapLayout::BottomLeft),
        Self::Layout(SnapLayout::BottomRight),
        Self::Layout(SnapLayout::Maximize),
        Self::Layout(SnapLayout::Center),
        Self::NextDisplay,
        Self::PreviousDisplay,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Layout(layout) => layout.as_str(),
            Self::NextDisplay => "next-display",
            Self::PreviousDisplay => "previous-display",
        }
    }

    pub const fn default_key(self) -> &'static str {
        match self {
            Self::Layout(SnapLayout::LeftHalf) => "Ctrl+Alt+Left",
            Self::Layout(SnapLayout::RightHalf) => "Ctrl+Alt+Right",
            Self::Layout(SnapLayout::TopHalf) => "Ctrl+Alt+Up",
            Self::Layout(SnapLayout::BottomHalf) => "Ctrl+Alt+Down",
            Self::Layout(SnapLayout::TopLeft) => "Ctrl+Alt+U",
            Self::Layout(SnapLayout::TopRight) => "Ctrl+Alt+I",
            Self::Layout(SnapLayout::BottomLeft) => "Ctrl+Alt+J",
            Self::Layout(SnapLayout::BottomRight) => "Ctrl+Alt+M",
            Self::Layout(SnapLayout::Maximize) => "Ctrl+Alt+Enter",
            Self::Layout(SnapLayout::Center) => "Ctrl+Alt+C",
            Self::NextDisplay => "Ctrl+Alt+Shift+Right",
            Self::PreviousDisplay => "Ctrl+Alt+Shift+Left",
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "next-display" => Some(Self::NextDisplay),
            "previous-display" => Some(Self::PreviousDisplay),
            other => SnapLayout::parse(other).map(Self::Layout),
        }
    }

    pub const fn moves_display(self) -> bool {
        matches!(self, Self::NextDisplay | Self::PreviousDisplay)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DisplayTarget<'a> {
    Current,
    Next,
    Previous,
    Id(&'a str),
}

#[derive(Debug, Clone, PartialEq)]
pub struct SnapPlan {
    pub window_id: u64,
    pub source_display_id: String,
    pub target_display_id: String,
    pub layout: SnapLayout,
    pub logical_frame: RectF,
    pub native_frame: Bounds,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlanProblem {
    NoWindow,
    OneDisplay,
    NoDisplay,
}

pub fn valid_unit(unit: f64) -> f64 {
    if unit.is_finite() && (MIN_DISPLAY_SCALE..=MAX_DISPLAY_SCALE).contains(&unit) {
        unit
    } else {
        1.0
    }
}

pub fn is_macos(system: &str) -> bool {
    system.eq_ignore_ascii_case("macos")
}

pub const fn is_usable_display(display: &Display) -> bool {
    display.bounds.width > 0 && display.bounds.height > 0
}

pub fn native_display(display: &Display, macos: bool) -> NativeDisplay {
    let scale = valid_unit(f64::from(display.scale));
    let unit = if macos { 1.0 } else { scale };
    let bounds = RectF::from_rect(display.bounds);
    let work = if display.work_area.width > 0 && display.work_area.height > 0 {
        RectF::from_rect(display.work_area)
    } else {
        bounds
    };
    NativeDisplay {
        id: display.id.clone(),
        bounds,
        work,
        scale,
        unit,
        primary: display.primary,
        origin: (0.0, 0.0),
    }
}

pub fn primary_unit_of(displays: &[NativeDisplay]) -> f64 {
    displays
        .iter()
        .find(|display| display.primary)
        .map_or(1.0, |display| valid_unit(display.unit))
}

pub fn arrange_one(display: &mut NativeDisplay, primary_unit: f64) {
    let own = valid_unit(display.unit);
    let axis = |value: f64| if value >= 0.0 { value / primary_unit } else { value / own };
    display.origin = (axis(display.bounds.x).round(), axis(display.bounds.y).round());
}

pub fn arrange(displays: &mut [NativeDisplay]) {
    let primary_unit = primary_unit_of(displays);
    for display in displays.iter_mut() {
        arrange_one(display, primary_unit);
    }
}

pub fn to_logical(display: &NativeDisplay, native: &RectF) -> RectF {
    let unit = valid_unit(display.unit);
    RectF::new(
        display.origin.0 + (native.x - display.bounds.x) / unit,
        display.origin.1 + (native.y - display.bounds.y) / unit,
        native.width / unit,
        native.height / unit,
    )
    .rounded()
}

pub fn to_native(display: &NativeDisplay, logical: &RectF) -> RectF {
    let unit = valid_unit(display.unit);
    RectF::new(
        display.bounds.x + (logical.x - display.origin.0) * unit,
        display.bounds.y + (logical.y - display.origin.1) * unit,
        logical.width * unit,
        logical.height * unit,
    )
    .rounded()
}

pub fn logical_display(display: &NativeDisplay) -> LogicalDisplay {
    let mut rect = to_logical(display, &display.bounds);
    rect.width = rect.width.max(1.0);
    rect.height = rect.height.max(1.0);
    let mut work_area = to_logical(display, &display.work);
    work_area.width = work_area.width.max(1.0);
    work_area.height = work_area.height.max(1.0);
    LogicalDisplay {
        id: display.id.clone(),
        rect,
        work_area,
        scale: display.scale,
        primary: display.primary,
    }
}

#[derive(Debug, Clone, Copy, Default)]
pub struct DisplayMatch {
    best_overlap: Option<(usize, f64)>,
    best_distance: Option<(usize, f64)>,
}

impl DisplayMatch {
    pub fn observe(&mut self, index: usize, display: &NativeDisplay, frame: &RectF) {
        let area = display.bounds.overlap(frame);
        if area > 0.0 && self.best_overlap.is_none_or(|(_, best)| !area.total_cmp(&best).is_lt()) {
            self.best_overlap = Some((index, area));
        }
        if self.best_overlap.is_none() {
            let dist = display.bounds.center_distance(frame);
            if self.best_distance.is_none_or(|(_, best)| dist.total_cmp(&best).is_lt()) {
                self.best_distance = Some((index, dist));
            }
        }
    }

    pub fn finish(self) -> Option<usize> {
        self.best_overlap.or(self.best_distance).map(|(index, _)| index)
    }
}

pub fn display_of(displays: &[NativeDisplay], frame: &RectF) -> Option<usize> {
    let mut matcher = DisplayMatch::default();
    for (index, display) in displays.iter().enumerate() {
        matcher.observe(index, display, frame);
    }
    matcher.finish()
}

pub fn display_order_cmp(a: &NativeDisplay, index_a: usize, b: &NativeDisplay, index_b: usize) -> Ordering {
    let (rect_a, rect_b) = (logical_display(a).rect, logical_display(b).rect);
    rect_a
        .x
        .total_cmp(&rect_b.x)
        .then_with(|| rect_a.y.total_cmp(&rect_b.y))
        .then_with(|| index_a.cmp(&index_b))
}

pub fn ordered_displays(displays: &[NativeDisplay]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..displays.len()).collect();
    order.sort_by(|a, b| display_order_cmp(&displays[*a], *a, &displays[*b], *b));
    order
}

#[derive(Debug, Clone, Copy)]
pub struct DisplayStepper {
    current: usize,
    forward: bool,
    wrap: usize,
    neighbor: Option<usize>,
}

impl DisplayStepper {
    pub const fn new(current: usize, forward: bool) -> Self {
        Self { current, forward, wrap: current, neighbor: None }
    }

    pub fn observe(&mut self, displays: &[NativeDisplay], index: usize) {
        let candidate = &displays[index];
        let anchor = &displays[self.current];
        if self.forward {
            if display_order_cmp(candidate, index, &displays[self.wrap], self.wrap).is_lt() {
                self.wrap = index;
            }
            if display_order_cmp(candidate, index, anchor, self.current).is_gt()
                && self.neighbor.is_none_or(|best| display_order_cmp(candidate, index, &displays[best], best).is_lt())
            {
                self.neighbor = Some(index);
            }
        } else {
            if display_order_cmp(candidate, index, &displays[self.wrap], self.wrap).is_gt() {
                self.wrap = index;
            }
            if display_order_cmp(candidate, index, anchor, self.current).is_lt()
                && self.neighbor.is_none_or(|best| display_order_cmp(candidate, index, &displays[best], best).is_gt())
            {
                self.neighbor = Some(index);
            }
        }
    }

    pub const fn finish(self) -> usize {
        match self.neighbor {
            Some(index) => index,
            None => self.wrap,
        }
    }
}

pub fn step_display(displays: &[NativeDisplay], current: usize, forward: bool) -> Option<usize> {
    if current >= displays.len() {
        return None;
    }
    let mut stepper = DisplayStepper::new(current, forward);
    for index in 0..displays.len() {
        stepper.observe(displays, index);
    }
    Some(stepper.finish())
}

pub fn pick_display(displays: &[NativeDisplay], current: usize, target: DisplayTarget<'_>) -> Option<usize> {
    if current >= displays.len() {
        return None;
    }
    match target {
        DisplayTarget::Current => Some(current),
        DisplayTarget::Next => step_display(displays, current, true),
        DisplayTarget::Previous => step_display(displays, current, false),
        DisplayTarget::Id("") => Some(current),
        DisplayTarget::Id(id) => displays.iter().position(|display| display.id == id),
    }
}

pub fn display_at_point(displays: &[NativeDisplay], preferred: usize, x: f64, y: f64) -> Option<usize> {
    let inside = |index: &usize| displays.get(*index).is_some_and(|display| logical_display(display).rect.contains(x, y));
    std::iter::once(preferred).chain(0..displays.len()).find(inside)
}

pub fn snap_rect(work: &RectF, layout: SnapLayout, current: &RectF) -> RectF {
    let half_width = (work.width / 2.0).floor();
    let half_height = (work.height / 2.0).floor();
    let left = RectF::new(work.x, work.y, half_width, work.height);
    let right = RectF::new(work.x + half_width, work.y, work.width - half_width, work.height);
    let top_y = work.y;
    let bottom_y = work.y + half_height;
    let bottom_h = work.height - half_height;
    match layout {
        SnapLayout::LeftHalf => left,
        SnapLayout::RightHalf => right,
        SnapLayout::TopHalf => RectF::new(work.x, top_y, work.width, half_height),
        SnapLayout::BottomHalf => RectF::new(work.x, bottom_y, work.width, bottom_h),
        SnapLayout::TopLeft => RectF::new(left.x, top_y, left.width, half_height),
        SnapLayout::TopRight => RectF::new(right.x, top_y, right.width, half_height),
        SnapLayout::BottomLeft => RectF::new(left.x, bottom_y, left.width, bottom_h),
        SnapLayout::BottomRight => RectF::new(right.x, bottom_y, right.width, bottom_h),
        SnapLayout::Maximize => *work,
        SnapLayout::Center => {
            let width = current.width.min(work.width).max(1.0).round();
            let height = current.height.min(work.height).max(1.0).round();
            RectF::new(
                (work.x + (work.width - width) / 2.0).round(),
                (work.y + (work.height - height) / 2.0).round(),
                width,
                height,
            )
        }
    }
}

pub fn is_effectively_maximized(window: &Window, logical_rect: &RectF, work_area: &RectF) -> bool {
    window.maximized || (!window.minimized && work_area.same_as(logical_rect))
}

pub fn detect_layout(logical_rect: &RectF, maximized: bool, work_area: &RectF) -> Option<SnapLayout> {
    if maximized {
        return Some(SnapLayout::Maximize);
    }
    SnapLayout::ALL
        .into_iter()
        .filter(|layout| *layout != SnapLayout::Center)
        .find(|layout| snap_rect(work_area, *layout, logical_rect).same_as(logical_rect))
}

fn outer_app_bundle(raw: &str) -> Option<&str> {
    let bytes = raw.as_bytes();
    let lower = raw.to_ascii_lowercase();
    let mut start = 0;
    while let Some(offset) = lower[start..].find(".app") {
        let at = start + offset;
        let after = at + 4;
        let boundary = after == bytes.len() || matches!(bytes[after], b'/' | b'\\');
        if boundary && at > 0 && !matches!(bytes[at - 1], b'/' | b'\\') {
            return Some(&raw[..after]);
        }
        start = after;
    }
    None
}

fn normalized_stem(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches(['/', '\\']);
    let last = trimmed.rsplit(['/', '\\']).next().unwrap_or(trimmed);
    let lowered = last.to_lowercase();
    for suffix in [".app", ".exe"] {
        if let Some(stem) = lowered.strip_suffix(suffix) {
            return stem.to_owned();
        }
    }
    lowered
}

fn has_visible_title(title: &str) -> bool {
    title.chars().take(TITLE_SCAN_CHARS).any(|ch| !ch.is_whitespace())
}

pub fn is_protected(window: &Window) -> bool {
    if window.pid == 0 {
        return true;
    }
    let Some(app) = window.app.as_ref() else {
        return false;
    };
    if app.own {
        return true;
    }
    let bundle_stem = outer_app_bundle(&app.path).map(normalized_stem).unwrap_or_default();
    let candidates = [
        normalized_stem(&app.name),
        normalized_stem(&app.file),
        normalized_stem(&app.path),
        bundle_stem,
    ];
    PROTECTED_APPS.iter().any(|blocked| candidates.iter().any(|name| name == blocked))
}

pub fn is_eligible(window: &Window) -> bool {
    !window.minimized
        && !is_protected(window)
        && window.bounds.width >= MIN_WINDOW_SIDE
        && window.bounds.height >= MIN_WINDOW_SIDE
}

pub fn is_eligible_on(window: &Window, system: &str) -> bool {
    is_eligible(window) && (is_macos(system) || has_visible_title(&window.title))
}

pub fn build_plan(
    window: &Window,
    displays: &[NativeDisplay],
    current: usize,
    target: usize,
    command: SnapCommand,
) -> SnapPlan {
    let source = &displays[current];
    let dest = &displays[target];
    let current_logical = to_logical(source, &RectF::from_bounds(window.bounds));
    let source_work = logical_display(source).work_area;
    let layout = match command {
        SnapCommand::Layout(layout) => layout,
        SnapCommand::NextDisplay | SnapCommand::PreviousDisplay => {
            let maximized = is_effectively_maximized(window, &current_logical, &source_work);
            detect_layout(&current_logical, maximized, &source_work).unwrap_or(SnapLayout::Center)
        }
    };
    let dest_work = logical_display(dest).work_area;
    let logical_frame = snap_rect(&dest_work, layout, &current_logical);
    let native_frame = to_native(dest, &logical_frame).to_bounds();
    SnapPlan {
        window_id: window.id,
        source_display_id: source.id.clone(),
        target_display_id: dest.id.clone(),
        layout,
        logical_frame,
        native_frame,
    }
}

pub fn plan_snap(
    front: Option<&Window>,
    displays: &[Display],
    system: &str,
    command: SnapCommand,
) -> Result<SnapPlan, PlanProblem> {
    let Some(window) = front.filter(|window| is_eligible_on(window, system)) else {
        return Err(PlanProblem::NoWindow);
    };
    let macos = is_macos(system);
    let mut arranged: Vec<NativeDisplay> = displays
        .iter()
        .filter(|display| is_usable_display(display))
        .map(|display| native_display(display, macos))
        .collect();
    if arranged.is_empty() {
        return Err(PlanProblem::NoDisplay);
    }
    if command.moves_display() && arranged.len() < 2 {
        return Err(PlanProblem::OneDisplay);
    }
    arrange(&mut arranged);
    let frame = RectF::from_bounds(window.bounds);
    let current = display_of(&arranged, &frame).ok_or(PlanProblem::NoDisplay)?;
    let target = match command {
        SnapCommand::Layout(_) => current,
        SnapCommand::NextDisplay => step_display(&arranged, current, true).ok_or(PlanProblem::OneDisplay)?,
        SnapCommand::PreviousDisplay => step_display(&arranged, current, false).ok_or(PlanProblem::OneDisplay)?,
    };
    Ok(build_plan(window, &arranged, current, target, command))
}
