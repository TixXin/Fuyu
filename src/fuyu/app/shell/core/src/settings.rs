mod fade;
mod language;
mod look;
mod material;
mod sides;
mod themes;
mod tuck;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::{
    bar::{
        closed::ClosedBar,
        gestures::BarGestures,
        items::Placement,
        peek::PeekSettings,
        room::{BAR_HEIGHT, MAX_STRIP_PERCENT, MIN_FIXED_WIDTH, MIN_STRIP_PERCENT, WidthMode},
    },
    motion::preset::MotionSettings,
    open::{
        collapse::{CollapseMode, Trigger},
        scenes::SceneSettings,
        session::HoverRules,
    },
    pages::{
        layout::PageLayout,
        shortcut::{DIGIT_MODIFIERS, NEXT, PREVIOUS},
        size::{BASE_HEIGHT, PanelSize, clean},
        start::StartPage,
        wheel::WheelModifier,
    },
    place::MonitorFollow,
};

pub use fade::{FADE_END_RANGE, FADE_FLOOR_RANGE, FADE_START_RANGE, Fade, FadeCurve, FadePreset, FadeToward};
pub use language::Language;
pub use material::Material;
pub use sides::{APART, Side};
pub use themes::{PRESETS, Preset};
pub use look::{
    DIM_OPACITY_RANGE, DIM_SECONDS_RANGE, FONT_SCALE_RANGE, Face, ISLAND_OPACITY_RANGE,
    LookSettings, OPACITY_RANGE, Shade,
};
pub use tuck::{
    IDLE_SECONDS_RANGE, MAX_RETRACT_DELAY_MS, MAX_TOUCH_DELAY_MS, Touched, TuckSettings,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum IslandForm {
    Auto,
    Top,
    Pill,
    Notch,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MenuBarPlacement {
    Below,
    Notch,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PowerMode {
    Normal,
    #[default]
    Smart,
    Saver,
}

impl PowerMode {
    pub fn interval(self, active: bool) -> std::time::Duration {
        let ms = match (self, active) {
            (Self::Normal, _) | (_, true) => 800,
            (Self::Smart, false) => 1_200,
            (Self::Saver, false) => 2_400,
        };
        std::time::Duration::from_millis(ms)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BarResize {
    #[default]
    Alt,
    Hold,
    Hover,
    Off,
}

pub const MIN_PANEL_HEIGHT: f64 = 320.0;
pub const MAX_CORNER_RADIUS: f64 = 60.0;
pub const MAX_BAR_CORNER_RADIUS: f64 = 22.0;
pub const MAX_OPEN_DELAY_MS: f64 = 1_000.0;
pub const MAX_CLOSE_DELAY_MS: f64 = 2_000.0;
pub const MAX_SWITCH_DELAY_MS: f64 = 1_000.0;
pub const MAX_PEEK_AUTO_EXPAND_MS: f64 = 2_500.0;
pub const BAR_HEIGHT_RANGE: (f64, f64) = (30.0, 44.0);
pub const BAR_EXTRA_RANGE: (f64, f64) = (-60.0, 7_340.0);
pub const BAR_FIXED_RANGE: (f64, f64) = (MIN_FIXED_WIDTH, 7_680.0);
pub const BAR_STRIP_RANGE: (f64, f64) = (MIN_STRIP_PERCENT, MAX_STRIP_PERCENT);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BarTextAlign {
    #[default]
    Left,
    Center,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CornerSplit {
    Follow,
    #[default]
    All,
    Pair,
    Each,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Corners {
    pub split: CornerSplit,
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

impl Corners {
    pub fn radii(&self, all: f64) -> [f64; 4] {
        match self.split {
            CornerSplit::Follow | CornerSplit::All => [all; 4],
            CornerSplit::Pair => [self.top_left, self.top_left, self.bottom_left, self.bottom_left],
            CornerSplit::Each => [self.top_left, self.top_right, self.bottom_right, self.bottom_left],
        }
    }

    pub fn set(&mut self, [top_left, top_right, bottom_right, bottom_left]: [f64; 4]) {
        (self.top_left, self.top_right, self.bottom_right, self.bottom_left) = (top_left, top_right, bottom_right, bottom_left);
    }

    fn cleaned(mut self, usual: f64, most: f64) -> Self {
        let radii = [self.top_left, self.top_right, self.bottom_right, self.bottom_left];
        self.set(radii.map(|radius| within(radius, usual, 0.0, most)));
        self
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct IslandSettings {
    pub trigger: Trigger,
    pub open_delay_ms: f64,
    pub close_delay_ms: f64,
    pub peek: PeekSettings,
    pub peek_auto_expand_ms: f64,
    pub hover_takes_keyboard: bool,
    pub opens_for_files: bool,
    pub collapse: CollapseMode,
    pub collapse_by_page: BTreeMap<String, CollapseMode>,
    pub panel: PanelSize,
    pub page_sizes: BTreeMap<String, PanelSize>,
    pub same_size_everywhere: bool,
    pub corner_radius: f64,
    pub bar_corner_radius: f64,
    pub corner_smoothing: f64,
    pub panel_corners: Corners,
    pub bar_corners: Corners,
    pub peek_corners: Corners,
    pub bar_height: f64,
    pub collapsed_scale: f64,
    pub expanded_scale: f64,
    pub bar_resize: BarResize,
    pub side_height: crate::bar::column::ColumnHeight,
    pub bar_mode: WidthMode,
    pub bar_width_extra: f64,
    pub bar_fixed_width: f64,
    pub bar_strip_percent: f64,
    pub bar_items: Vec<Placement>,
    pub closed: ClosedBar,
    pub gestures: BarGestures,
    pub shows_more: bool,
    pub shows_name: bool,
    pub shows_text: bool,
    pub text_align: BarTextAlign,
    pub motion: MotionSettings,
    pub start: StartPage,
    pub fixed_page: Option<String>,
    pub layout: PageLayout,
    pub hover_switch: bool,
    pub hover_switch_delay_ms: f64,
    pub wheel_switch: bool,
    pub wheel_modifier: WheelModifier,
    pub arrows: bool,
    pub arrow_keys: bool,
    pub swipe: bool,
    pub digits: String,
    pub next: String,
    pub previous: String,
    pub tuck: TuckSettings,
    pub scenes: SceneSettings,
    pub screen: MonitorFollow,
    pub power_mode: PowerMode,
    pub wishes: crate::arbiter::desk::Wishes,
    pub form: IslandForm,
    pub menu_bar_placement: MenuBarPlacement,
    pub margin_y: f64,
}

impl Default for IslandSettings {
    fn default() -> Self {
        Self {
            trigger: Trigger::Preview,
            open_delay_ms: 0.0,
            close_delay_ms: 0.0,
            peek: PeekSettings::default(),
            peek_auto_expand_ms: 0.0,
            hover_takes_keyboard: false,
            opens_for_files: true,
            collapse: CollapseMode::Leave,
            collapse_by_page: BTreeMap::new(),
            panel: PanelSize {
                width: 800.0,
                height: BASE_HEIGHT,
            },
            page_sizes: BTreeMap::new(),
            same_size_everywhere: false,
            corner_radius: 24.0,
            bar_corner_radius: MAX_BAR_CORNER_RADIUS,
            corner_smoothing: 100.0,
            panel_corners: Corners::default(),
            bar_corners: Corners::default(),
            peek_corners: Corners { split: CornerSplit::Follow, ..Corners::default() },
            bar_height: BAR_HEIGHT,
            collapsed_scale: 1.0,
            expanded_scale: 1.0,
            bar_resize: BarResize::Alt,
            side_height: crate::bar::column::ColumnHeight::Panel,
            bar_mode: WidthMode::Fixed,
            bar_width_extra: 0.0,
            bar_fixed_width: 220.0,
            bar_strip_percent: 85.0,
            bar_items: Vec::new(),
            closed: ClosedBar::default(),
            gestures: BarGestures::default(),
            shows_more: true,
            shows_name: false,
            shows_text: true,
            text_align: BarTextAlign::Left,
            motion: MotionSettings::default(),
            start: StartPage::Last,
            fixed_page: None,
            layout: PageLayout::default(),
            hover_switch: false,
            hover_switch_delay_ms: 0.0,
            wheel_switch: false,
            wheel_modifier: WheelModifier::Off,
            arrows: true,
            arrow_keys: true,
            swipe: true,
            digits: DIGIT_MODIFIERS.to_owned(),
            next: NEXT.to_owned(),
            previous: PREVIOUS.to_owned(),
            tuck: TuckSettings::default(),
            scenes: SceneSettings::default(),
            screen: MonitorFollow::Primary,
            power_mode: PowerMode::Smart,
            wishes: Default::default(),
            form: if cfg!(target_os = "macos") { IslandForm::Auto } else { IslandForm::Top },
            menu_bar_placement: if cfg!(target_os = "macos") { MenuBarPlacement::Notch } else { MenuBarPlacement::Below },
            margin_y: 0.0,
        }
    }
}

fn within(value: f64, usual: f64, least: f64, most: f64) -> f64 {
    if value.is_finite() {
        value.clamp(least, most)
    } else {
        usual
    }
}

impl IslandSettings {
    #[must_use]
    pub fn panel_radii(&self) -> [f64; 4] {
        self.panel_corners.radii(self.corner_radius)
    }

    pub fn bar_radii(&self) -> [f64; 4] {
        self.bar_corners.radii(self.bar_corner_radius)
    }

    pub fn peek_radii(&self) -> [f64; 4] {
        match self.peek_corners.split {
            CornerSplit::Follow => self.bar_radii(),
            CornerSplit::All => [self.peek_corners.top_left; 4],
            CornerSplit::Pair | CornerSplit::Each => self.peek_corners.radii(self.bar_corner_radius),
        }
    }

    pub fn corner_exponent(&self) -> f32 {
        (1.0 + self.corner_smoothing as f32 / 100.0).exp2()
    }

    pub fn cleaned(self) -> Self {
        let usual = Self::default();
        let panel = self.panel.clamped().unwrap_or(usual.panel);
        Self {
            open_delay_ms: within(
                self.open_delay_ms,
                usual.open_delay_ms,
                0.0,
                MAX_OPEN_DELAY_MS,
            ),
            close_delay_ms: within(
                self.close_delay_ms,
                usual.close_delay_ms,
                0.0,
                MAX_CLOSE_DELAY_MS,
            ),
            margin_y: within(self.margin_y, 0.0, 0.0, 160.0),
            peek: self.peek.cleaned(),
            peek_auto_expand_ms: within(
                self.peek_auto_expand_ms,
                usual.peek_auto_expand_ms,
                0.0,
                MAX_PEEK_AUTO_EXPAND_MS,
            ),
            panel: PanelSize {
                height: panel.height.max(MIN_PANEL_HEIGHT),
                ..panel
            },
            page_sizes: clean(self.page_sizes),
            corner_radius: within(
                self.corner_radius,
                usual.corner_radius,
                0.0,
                MAX_CORNER_RADIUS,
            ),
            bar_corner_radius: within(self.bar_corner_radius, usual.bar_corner_radius, 0.0, MAX_BAR_CORNER_RADIUS),
            corner_smoothing: within(self.corner_smoothing, usual.corner_smoothing, 0.0, 100.0),
            panel_corners: self.panel_corners.cleaned(usual.corner_radius, MAX_CORNER_RADIUS),
            bar_corners: self.bar_corners.cleaned(usual.bar_corner_radius, MAX_BAR_CORNER_RADIUS),
            peek_corners: self.peek_corners.cleaned(usual.bar_corner_radius, MAX_CORNER_RADIUS),
            collapsed_scale: within(self.collapsed_scale, 1.0, 0.75, 1.4),
            expanded_scale: within(self.expanded_scale, 1.0, 0.75, 1.4),
            side_height: match self.side_height {
                crate::bar::column::ColumnHeight::Custom(height) =>
                    crate::bar::column::ColumnHeight::Custom(within(height, 320.0, 120.0, 640.0)),
                mode => mode,
            },
            bar_height: within(
                self.bar_height,
                usual.bar_height,
                BAR_HEIGHT_RANGE.0,
                BAR_HEIGHT_RANGE.1,
            ),
            bar_width_extra: within(
                self.bar_width_extra,
                0.0,
                BAR_EXTRA_RANGE.0,
                BAR_EXTRA_RANGE.1,
            ),
            bar_fixed_width: within(
                self.bar_fixed_width,
                usual.bar_fixed_width,
                BAR_FIXED_RANGE.0,
                BAR_FIXED_RANGE.1,
            ),
            bar_strip_percent: within(
                self.bar_strip_percent,
                usual.bar_strip_percent,
                BAR_STRIP_RANGE.0,
                BAR_STRIP_RANGE.1,
            ),
            closed: self.closed.cleaned(),
            tuck: self.tuck.cleaned(),
            scenes: self.scenes.cleaned(),
            layout: self.layout.cleaned(),
            hover_switch_delay_ms: within(
                self.hover_switch_delay_ms,
                0.0,
                0.0,
                MAX_SWITCH_DELAY_MS,
            ),
            ..self
        }
    }

    pub fn largest_panel(&self) -> PanelSize {
        let sizes = self.page_sizes.values().chain([&self.panel]);
        sizes.fold(
            PanelSize {
                width: 0.0,
                height: 0.0,
            },
            |most, size| PanelSize {
                width: most.width.max(size.width),
                height: most.height.max(size.height),
            },
        )
    }

    pub fn widest_bar(&self, screen_width: f64) -> f64 {
        match self.bar_mode {
            WidthMode::Auto => (self.bar_width_extra + 340.0).max(520.0),
            WidthMode::Fixed => self.bar_fixed_width,
            WidthMode::Strip => screen_width,
        }
    }

    pub fn hover_rules(&self, on_button: bool, closes_on_leave: bool) -> HoverRules {
        HoverRules {
            trigger: self.trigger,
            open_delay_ms: self.open_delay_ms,
            close_delay_ms: self.close_delay_ms,
            on_button,
            closes_on_leave,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_install_opens_on_preview_with_the_documented_sizes() {
        let settings = IslandSettings::default();
        assert_eq!(settings.trigger, Trigger::Preview);
        assert_eq!(settings.collapse, CollapseMode::Leave);
        assert_eq!(
            (settings.panel.width, settings.panel.height),
            (800.0, 320.0)
        );
        assert_eq!((settings.corner_radius, settings.bar_height), (24.0, 36.0));
        assert_eq!((settings.bar_mode, settings.bar_fixed_width), (WidthMode::Fixed, 220.0));
        assert_eq!(settings.clone().cleaned(), settings);
    }

    #[test]
    fn what_is_saved_reads_back_the_same_and_an_older_file_gets_the_usual_rest() {
        let page = || "demo/main".to_owned();
        let settings = IslandSettings {
            trigger: Trigger::Click,
            collapse_by_page: BTreeMap::from([(page(), CollapseMode::Manual)]),
            page_sizes: BTreeMap::from([(page(), IslandSettings::default().panel)]),
            bar_items: vec![Placement::new("clock", Default::default())],
            fixed_page: Some(page()),
            ..IslandSettings::default()
        };
        let text = serde_json::to_string(&settings).expect("it can be saved");
        assert_eq!(serde_json::from_str(&text).ok(), Some(settings));
        let older = r#"{ "corner_radius": 10.0, "motion": { "speed": 2.0 }, "gone": 1 }"#;
        let older: IslandSettings = serde_json::from_str(older).expect("an older file");
        assert_eq!((older.corner_radius, older.motion.speed), (10.0, 2.0));
        assert_eq!(older.panel, IslandSettings::default().panel);
    }

    #[test]
    fn values_out_of_range_are_brought_back() {
        let settings = IslandSettings {
            open_delay_ms: -5.0,
            close_delay_ms: f64::NAN,
            peek_auto_expand_ms: 9_000.0,
            corner_radius: 900.0,
            bar_height: 4.0,
            bar_strip_percent: 10.0,
            panel: PanelSize {
                width: 100.0,
                height: 100.0,
            },
            ..IslandSettings::default()
        }
        .cleaned();
        assert_eq!(
            (settings.open_delay_ms, settings.close_delay_ms),
            (0.0, 0.0)
        );
        assert_eq!(settings.peek_auto_expand_ms, MAX_PEEK_AUTO_EXPAND_MS);
        assert_eq!(settings.corner_radius, MAX_CORNER_RADIUS);
        assert_eq!(
            (settings.bar_height, settings.bar_strip_percent),
            (30.0, 50.0)
        );
        assert_eq!(
            (settings.panel.width, settings.panel.height),
            (480.0, 320.0)
        );
    }
}
