use serde::Serialize;

const EDGE_TOLERANCE: f64 = 2.0;

const PROTECTED_APPS: &[&str] = &[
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

#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ManagedRect {
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
}

impl ManagedRect {
    pub(crate) const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }

    fn right(&self) -> f64 {
        self.x + self.width
    }

    fn bottom(&self) -> f64 {
        self.y + self.height
    }

    fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    fn overlap(&self, other: &ManagedRect) -> f64 {
        let width = self.right().min(other.right()) - self.x.max(other.x);
        let height = self.bottom().min(other.bottom()) - self.y.max(other.y);
        if width > 0.0 && height > 0.0 {
            width * height
        } else {
            0.0
        }
    }

    fn center_distance(&self, other: &ManagedRect) -> f64 {
        let dx = (self.x + self.width / 2.0) - (other.x + other.width / 2.0);
        let dy = (self.y + self.height / 2.0) - (other.y + other.height / 2.0);
        dx.hypot(dy)
    }

    fn rounded(&self) -> Self {
        Self::new(self.x.round(), self.y.round(), self.width.round(), self.height.round())
    }

    pub(crate) fn same_as(&self, other: &ManagedRect) -> bool {
        (self.x - other.x).abs() <= EDGE_TOLERANCE
            && (self.y - other.y).abs() <= EDGE_TOLERANCE
            && (self.width - other.width).abs() <= EDGE_TOLERANCE
            && (self.height - other.height).abs() <= EDGE_TOLERANCE
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NativeDisplay {
    pub(crate) id: String,
    pub(crate) bounds: ManagedRect,
    pub(crate) work: ManagedRect,
    pub(crate) scale: f64,
    pub(crate) unit: f64,
    pub(crate) primary: bool,
    pub(crate) origin: (f64, f64),
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NativeWindowInfo {
    pub(crate) id: u64,
    pub(crate) pid: u32,
    pub(crate) app: String,
    pub(crate) exe: String,
    pub(crate) title: String,
    pub(crate) frame: ManagedRect,
    pub(crate) focused: bool,
    pub(crate) minimized: bool,
    pub(crate) maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
#[cfg_attr(test, ts(rename_all = "camelCase"))]
pub(crate) struct ManagedDisplay {
    pub(crate) id: String,
    pub(crate) rect: ManagedRect,
    pub(crate) work_area: ManagedRect,
    pub(crate) scale: f64,
    pub(crate) primary: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ManagedWindow {
    pub(crate) id: String,
    pub(crate) title: String,
    pub(crate) app: String,
    pub(crate) pid: u32,
    pub(crate) rect: ManagedRect,
    pub(crate) display: String,
    pub(crate) focused: bool,
    pub(crate) minimized: bool,
    pub(crate) maximized: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct ManagedWindowList {
    pub(crate) windows: Vec<ManagedWindow>,
    pub(crate) displays: Vec<ManagedDisplay>,
    #[cfg_attr(test, ts(type = "number"))]
    pub(crate) at: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnapLayout {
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
    pub(crate) fn parse(value: &str) -> Option<Self> {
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

fn valid_unit(unit: f64) -> f64 {
    if unit.is_finite() && unit > 0.0 {
        unit
    } else {
        1.0
    }
}

pub(crate) fn arrange(displays: &mut [NativeDisplay]) {
    let primary_unit = displays
        .iter()
        .find(|display| display.primary)
        .map_or(1.0, |display| valid_unit(display.unit));
    for display in displays.iter_mut() {
        let own = valid_unit(display.unit);
        let axis = |value: f64| if value >= 0.0 { value / primary_unit } else { value / own };
        display.origin = (axis(display.bounds.x).round(), axis(display.bounds.y).round());
    }
}

pub(crate) fn to_logical(display: &NativeDisplay, native: &ManagedRect) -> ManagedRect {
    let unit = valid_unit(display.unit);
    ManagedRect::new(
        display.origin.0 + (native.x - display.bounds.x) / unit,
        display.origin.1 + (native.y - display.bounds.y) / unit,
        native.width / unit,
        native.height / unit,
    )
    .rounded()
}

pub(crate) fn to_native(display: &NativeDisplay, logical: &ManagedRect) -> ManagedRect {
    let unit = valid_unit(display.unit);
    ManagedRect::new(
        display.bounds.x + (logical.x - display.origin.0) * unit,
        display.bounds.y + (logical.y - display.origin.1) * unit,
        logical.width * unit,
        logical.height * unit,
    )
    .rounded()
}

pub(crate) fn logical_display(display: &NativeDisplay) -> ManagedDisplay {
    ManagedDisplay {
        id: display.id.clone(),
        rect: to_logical(display, &display.bounds),
        work_area: to_logical(display, &display.work),
        scale: display.scale,
        primary: display.primary,
    }
}

pub(crate) fn display_of(displays: &[NativeDisplay], frame: &ManagedRect) -> Option<usize> {
    let best = displays
        .iter()
        .enumerate()
        .map(|(index, display)| (index, display.bounds.overlap(frame)))
        .filter(|(_, area)| *area > 0.0)
        .max_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(index, _)| index);
    best.or_else(|| {
        displays
            .iter()
            .enumerate()
            .min_by(|a, b| a.1.bounds.center_distance(frame).total_cmp(&b.1.bounds.center_distance(frame)))
            .map(|(index, _)| index)
    })
}

pub(crate) fn managed_window(window: &NativeWindowInfo, displays: &[NativeDisplay]) -> ManagedWindow {
    let display = display_of(displays, &window.frame).and_then(|index| displays.get(index));
    let rect = display.map_or(window.frame, |display| to_logical(display, &window.frame));
    let fills_work = display.is_some_and(|display| !window.minimized && logical_display(display).work_area.same_as(&rect));
    ManagedWindow {
        id: window.id.to_string(),
        title: window.title.clone(),
        app: window.app.clone(),
        pid: window.pid,
        rect,
        display: display.map(|display| display.id.clone()).unwrap_or_default(),
        focused: window.focused,
        minimized: window.minimized,
        maximized: window.maximized || fills_work,
    }
}

pub(crate) fn ordered_displays(displays: &[NativeDisplay]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..displays.len()).collect();
    order.sort_by(|a, b| {
        let (a, b) = (logical_display(&displays[*a]).rect, logical_display(&displays[*b]).rect);
        a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y))
    });
    order
}

pub(crate) fn pick_display(displays: &[NativeDisplay], current: usize, target: &str) -> Option<usize> {
    let order = ordered_displays(displays);
    let position = order.iter().position(|index| *index == current)?;
    let count = order.len();
    match target {
        "" | "current" => Some(current),
        "next" => order.get((position + 1) % count).copied(),
        "previous" => order.get((position + count - 1) % count).copied(),
        id => displays.iter().position(|display| display.id == id),
    }
}

pub(crate) fn display_at_point(displays: &[NativeDisplay], preferred: usize, x: f64, y: f64) -> Option<usize> {
    let inside = |index: &usize| displays.get(*index).is_some_and(|display| logical_display(display).rect.contains(x, y));
    std::iter::once(preferred).chain(0..displays.len()).find(inside)
}

pub(crate) fn snap_rect(work: &ManagedRect, layout: SnapLayout, current: &ManagedRect) -> ManagedRect {
    let half_width = (work.width / 2.0).floor();
    let half_height = (work.height / 2.0).floor();
    let left = ManagedRect::new(work.x, work.y, half_width, work.height);
    let right = ManagedRect::new(work.x + half_width, work.y, work.width - half_width, work.height);
    let top_height = ManagedRect::new(0.0, work.y, 0.0, half_height);
    let bottom_height = ManagedRect::new(0.0, work.y + half_height, 0.0, work.height - half_height);
    let corner = |column: ManagedRect, row: ManagedRect| ManagedRect::new(column.x, row.y, column.width, row.height);
    match layout {
        SnapLayout::LeftHalf => left,
        SnapLayout::RightHalf => right,
        SnapLayout::TopHalf => ManagedRect::new(work.x, top_height.y, work.width, top_height.height),
        SnapLayout::BottomHalf => ManagedRect::new(work.x, bottom_height.y, work.width, bottom_height.height),
        SnapLayout::TopLeft => corner(left, top_height),
        SnapLayout::TopRight => corner(right, top_height),
        SnapLayout::BottomLeft => corner(left, bottom_height),
        SnapLayout::BottomRight => corner(right, bottom_height),
        SnapLayout::Maximize => *work,
        SnapLayout::Center => {
            let width = current.width.min(work.width).max(1.0).round();
            let height = current.height.min(work.height).max(1.0).round();
            ManagedRect::new(
                (work.x + (work.width - width) / 2.0).round(),
                (work.y + (work.height - height) / 2.0).round(),
                width,
                height,
            )
        }
    }
}

fn file_stem(path: &str) -> String {
    let last = path.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or(path);
    let lowered = last.to_lowercase();
    for suffix in [".app", ".exe"] {
        if let Some(stem) = lowered.strip_suffix(suffix) {
            return stem.to_owned();
        }
    }
    lowered
}

pub(crate) fn is_protected(window: &NativeWindowInfo, own_pid: u32) -> bool {
    if window.pid == own_pid || window.pid == 0 {
        return true;
    }
    let stem = file_stem(&window.exe);
    let name = window.app.trim().to_lowercase();
    PROTECTED_APPS.iter().any(|blocked| stem == *blocked || name == *blocked)
}

#[cfg(test)]
#[path = "windows_manage_layout_tests.rs"]
mod tests;
