use serde::{Deserialize, Serialize};

use crate::pages::layout::{Dock, Sides};

pub const ALONG_RANGE: (f64, f64) = (0.14, 0.86);
pub const HOVER_RANGE: (f64, f64) = (0.0, 600.0);
pub const LEAVE_RANGE: (f64, f64) = (150.0, 1_500.0);
pub const DRAWER_WIDTH_RANGE: (f64, f64) = (300.0, 520.0);
pub const DRAWER_HEIGHT_RANGE: (f64, f64) = (400.0, 660.0);
pub const RADIUS_RANGE: (f64, f64) = (6.0, 22.0);
pub const GAP_RANGE: (f64, f64) = (0.0, 14.0);
pub const HANDLE_WIDTH_RANGE: (f64, f64) = (6.0, 16.0);
pub const HANDLE_HEIGHT_RANGE: (f64, f64) = (56.0, 160.0);
pub const HANDLE_OPACITY_RANGE: (f64, f64) = (20.0, 100.0);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WingEdge {
    Left,
    Right,
}

impl WingEdge {
    pub const BOTH: [Self; 2] = [Self::Left, Self::Right];

    pub const fn dock(self) -> Dock {
        match self {
            Self::Left => Dock::Left,
            Self::Right => Dock::Right,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Opens {
    #[default]
    Hover,
    Click,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reveals {
    #[default]
    Auto,
    HoverItem,
    Click,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum StripLook {
    #[default]
    Label,
    Icon,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum HeaderLook {
    #[default]
    Full,
    Icons,
    Minimal,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Density {
    #[default]
    Cozy,
    Compact,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Side {
    pub on: bool,
    pub along: f64,
    pub pinned: bool,
    pub last_page: Option<String>,
}

impl Default for Side {
    fn default() -> Self {
        Self {
            on: false,
            along: 0.5,
            pinned: false,
            last_page: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WingSettings {
    pub left: Side,
    pub right: Side,
    pub strip: bool,
    pub opens: Opens,
    pub reveals: Reveals,
    pub hover_delay_ms: f64,
    pub leave_delay_ms: f64,
    pub drawer_width: f64,
    pub drawer_height: f64,
    pub radius: f64,
    pub gap: f64,
    pub handle_width: f64,
    pub handle_height: f64,
    pub handle_opacity: f64,
    pub handle_dot: bool,
    pub strip_look: StripLook,
    pub header: HeaderLook,
    pub density: Density,
    pub takes_files: bool,
    pub hides_in_fullscreen: bool,
}

impl Default for WingSettings {
    fn default() -> Self {
        Self {
            left: Side::default(),
            right: Side::default(),
            strip: true,
            opens: Opens::Hover,
            reveals: Reveals::Auto,
            hover_delay_ms: 200.0,
            leave_delay_ms: 360.0,
            drawer_width: 380.0,
            drawer_height: 540.0,
            radius: 14.0,
            gap: 6.0,
            handle_width: 9.0,
            handle_height: 84.0,
            handle_opacity: 78.0,
            handle_dot: true,
            strip_look: StripLook::Label,
            header: HeaderLook::Full,
            density: Density::Cozy,
            takes_files: true,
            hides_in_fullscreen: true,
        }
    }
}

fn within(value: f64, (least, most): (f64, f64), usual: f64) -> f64 {
    if value.is_finite() {
        value.clamp(least, most)
    } else {
        usual
    }
}

impl Side {
    fn cleaned(self) -> Self {
        Self {
            along: within(self.along, ALONG_RANGE, 0.5),
            last_page: self.last_page.filter(|page| !page.is_empty()),
            ..self
        }
    }
}

impl WingSettings {
    pub fn cleaned(self) -> Self {
        let usual = Self::default();
        let whole = |value: f64, range, usual| within(value, range, usual).round();
        Self {
            left: self.left.cleaned(),
            right: self.right.cleaned(),
            hover_delay_ms: whole(self.hover_delay_ms, HOVER_RANGE, usual.hover_delay_ms),
            leave_delay_ms: whole(self.leave_delay_ms, LEAVE_RANGE, usual.leave_delay_ms),
            drawer_width: whole(self.drawer_width, DRAWER_WIDTH_RANGE, usual.drawer_width),
            drawer_height: whole(self.drawer_height, DRAWER_HEIGHT_RANGE, usual.drawer_height),
            radius: whole(self.radius, RADIUS_RANGE, usual.radius),
            gap: whole(self.gap, GAP_RANGE, usual.gap),
            handle_width: whole(self.handle_width, HANDLE_WIDTH_RANGE, usual.handle_width),
            handle_height: whole(self.handle_height, HANDLE_HEIGHT_RANGE, usual.handle_height),
            handle_opacity: whole(
                self.handle_opacity,
                HANDLE_OPACITY_RANGE,
                usual.handle_opacity,
            ),
            ..self
        }
    }

    pub const fn side(&self, edge: WingEdge) -> &Side {
        match edge {
            WingEdge::Left => &self.left,
            WingEdge::Right => &self.right,
        }
    }

    pub const fn side_mut(&mut self, edge: WingEdge) -> &mut Side {
        match edge {
            WingEdge::Left => &mut self.left,
            WingEdge::Right => &mut self.right,
        }
    }

    pub fn sides(&self, island: Option<WingEdge>) -> Sides {
        Sides {
            left: self.left.on && island != Some(WingEdge::Left),
            right: self.right.on && island != Some(WingEdge::Right),
        }
    }
}
