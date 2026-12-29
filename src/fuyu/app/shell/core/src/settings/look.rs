use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::{FADE_END_RANGE, FADE_FLOOR_RANGE, FADE_START_RANGE, FadeCurve, FadeToward, Material, Side, within};
use crate::open::dim::{Fading, SeeThrough};

pub const FONT_SCALE_RANGE: (f64, f64) = (0.85, 1.25);
pub const OPACITY_RANGE: (f64, f64) = (0.2, 1.0);
pub const ISLAND_OPACITY_RANGE: (f64, f64) = (0.2, 1.0);
pub const DIM_SECONDS_RANGE: (f64, f64) = (1.0, 3_600.0);
pub const DIM_OPACITY_RANGE: (f64, f64) = (0.05, 0.9);
const WHITE: u32 = u32::from_be_bytes([0, u8::MAX, u8::MAX, u8::MAX]);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Shade {
    #[default]
    Dark,
    Light,
    System,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Face {
    #[default]
    Usual,
    Pixel,
    Rounded,
    Serif,
    Mono,
}

impl Face {
    pub fn families(self) -> &'static [&'static str] {
        match self {
            Self::Usual => &[],
            Self::Pixel => &["Fusion Pixel 12px Proportional zh_hans", "Fusion Pixel"],
            Self::Rounded => &["SF Pro Rounded", "PingFang SC", "Microsoft YaHei UI"],
            Self::Serif => &["Songti SC", "STSong", "Noto Serif CJK SC", "SimSun", "Georgia"],
            Self::Mono => &["JetBrains Mono", "Cascadia Code", "SF Mono", "Cascadia Mono", "Consolas"],
        }
    }

    pub fn family(self, installed: &[String]) -> Option<&'static str> {
        self.families()
            .iter()
            .copied()
            .find(|family| installed.iter().any(|name| name == family))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookSettings {
    pub shade: Shade,
    pub accent_from_system: bool,
    pub accent: Option<u32>,
    pub base: Option<u32>,
    pub ink: Option<u32>,
    pub face: Face,
    pub font: Option<String>,
    pub custom_font: Option<String>,
    pub font_scale: f64,
    pub material: Option<Material>,
    pub when_closed: Map<String, Value>,
    pub when_peek: Map<String, Value>,
    pub opacity: f64,
    pub island_opacity: f64,
    pub fade: bool,
    pub fade_start: f64,
    pub fade_end: f64,
    pub fade_floor: f64,
    pub fade_curve: FadeCurve,
    pub fade_toward: FadeToward,
    pub fade_color: Option<u32>,
    pub fade_bar: bool,
    pub idle_dim: bool,
    pub idle_dim_seconds: f64,
    pub idle_dim_opacity: f64,
}

impl Default for LookSettings {
    fn default() -> Self {
        Self {
            shade: Shade::Dark,
            accent_from_system: false,
            accent: None,
            base: None,
            ink: None,
            face: Face::Usual,
            font: None,
            custom_font: None,
            font_scale: 1.0,
            material: Some(Material::Liquid),
            when_closed: [("material", json!(Material::Solid)), ("opacity", json!(1.0)), ("fade", json!(false))]
                .map(|(name, value)| (name.to_owned(), value))
                .into_iter()
                .collect(),
            when_peek: Map::new(),
            opacity: Material::Liquid.usual_opacity(),
            island_opacity: 1.0,
            fade: true,
            fade_start: 0.45,
            fade_end: 0.95,
            fade_floor: 0.4,
            fade_curve: FadeCurve::Smooth,
            fade_toward: FadeToward::Auto,
            fade_color: None,
            fade_bar: true,
            idle_dim: false,
            idle_dim_seconds: 30.0,
            idle_dim_opacity: 0.35,
        }
    }
}

#[cfg(test)]
impl LookSettings {
    pub(crate) fn plain() -> Self {
        Self { material: None, opacity: 1.0, fade: false, when_closed: Map::new(), ..Self::default() }
    }
}

impl LookSettings {
    pub fn cleaned(self) -> Self {
        let color = |color: Option<u32>| color.filter(|color| *color <= WHITE);
        let named = |name: Option<String>| {
            name.map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
        };
        let usual = Self::default();
        let held =
            |value: f64, usual: f64, (least, most): (f64, f64)| within(value, usual, least, most);
        Self {
            shade: self.shade,
            accent_from_system: self.accent_from_system,
            accent: color(self.accent),
            base: color(self.base),
            ink: color(self.ink),
            face: self.face,
            font: named(self.font),
            custom_font: named(self.custom_font),
            font_scale: held(self.font_scale, usual.font_scale, FONT_SCALE_RANGE),
            material: self.material,
            when_closed: self.when_closed,
            when_peek: self.when_peek,
            opacity: held(self.opacity, usual.opacity, OPACITY_RANGE),
            island_opacity: held(
                self.island_opacity,
                usual.island_opacity,
                ISLAND_OPACITY_RANGE,
            ),
            fade: self.fade,
            fade_start: held(self.fade_start, usual.fade_start, FADE_START_RANGE),
            fade_end: held(self.fade_end, usual.fade_end, FADE_END_RANGE),
            fade_floor: held(self.fade_floor, usual.fade_floor, FADE_FLOOR_RANGE),
            fade_curve: self.fade_curve,
            fade_toward: self.fade_toward,
            fade_color: color(self.fade_color),
            fade_bar: self.fade_bar,
            idle_dim: self.idle_dim,
            idle_dim_seconds: held(
                self.idle_dim_seconds,
                usual.idle_dim_seconds,
                DIM_SECONDS_RANGE,
            ),
            idle_dim_opacity: held(
                self.idle_dim_opacity,
                usual.idle_dim_opacity,
                DIM_OPACITY_RANGE,
            ),
        }
    }

    pub fn material(&self) -> Material {
        self.material.unwrap_or(if self.opacity < 1.0 { Material::Clear } else { Material::Solid })
    }

    pub fn put_on(&mut self, material: Material) {
        self.material = Some(material);
        self.opacity = material.usual_opacity();
    }

    pub fn see_through(&self) -> SeeThrough {
        let open = self.on(Side::Open).worn();
        let apart = |side| Some(self.on(side).worn()).filter(|worn| *worn != open);
        SeeThrough {
            material: open.material,
            fade: open.fade,
            ground: open.ground,
            closed: apart(Side::Closed),
            peek: apart(Side::Peek),
            island: self.island_opacity,
            idle: self.idle_dim.then_some(Fading {
                after_ms: self.idle_dim_seconds * 1e3,
                down_to: self.idle_dim_opacity,
            }),
        }
    }

    pub fn is_dark(&self, system_is_dark: bool) -> bool {
        match self.shade {
            Shade::Dark => true,
            Shade::Light => false,
            Shade::System => system_is_dark,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_makes_no_sense_goes_back_to_automatic() {
        let look = LookSettings {
            accent: Some(WHITE),
            base: Some(WHITE + 1),
            font: Some("  ".to_owned()),
            font_scale: 3.0,
            ..LookSettings::default()
        }
        .cleaned();
        assert_eq!(
            (look.accent, look.base, look.font),
            (Some(WHITE), None, None)
        );
        assert_eq!(look.font_scale, 1.25);
        let lost = LookSettings {
            font_scale: f64::NAN,
            ..LookSettings::default()
        };
        assert_eq!(lost.cleaned().font_scale, 1.0);
    }

    #[test]
    fn a_face_takes_the_first_family_this_computer_has() {
        let installed = ["SimSun".to_owned(), "Consolas".to_owned()];
        assert_eq!(Face::Serif.family(&installed), Some("SimSun"));
        assert_eq!(Face::Mono.family(&installed), Some("Consolas"));
        assert_eq!(Face::Rounded.family(&installed), None);
        assert_eq!(Face::Usual.family(&installed), None);
    }

    #[test]
    fn see_through_is_kept_in_bounds_and_only_dims_when_it_is_on() {
        assert_eq!(
            LookSettings::plain().see_through(),
            SeeThrough::default()
        );
        let look = LookSettings {
            opacity: 0.1,
            island_opacity: 0.0,
            idle_dim: true,
            idle_dim_seconds: 0.0,
            idle_dim_opacity: 2.0,
            ..LookSettings::plain()
        };
        let seen = look.cleaned().see_through();
        assert_eq!((seen.ground, seen.island), (0.2, 0.2));
        let idle = Fading {
            after_ms: 1_000.0,
            down_to: 0.9,
        };
        assert_eq!(seen.idle, Some(idle));
    }

    #[test]
    fn an_older_see_through_island_is_clear_and_a_solid_one_ignores_the_old_share() {
        let mut look = LookSettings { opacity: 0.7, ..LookSettings::plain() };
        assert_eq!((look.material(), look.see_through().ground), (Material::Clear, 0.7));
        look.material = Some(Material::Solid);
        assert_eq!(look.see_through().ground, 1.0);
        look.put_on(Material::Frosted);
        assert_eq!(look.see_through().ground, Material::Frosted.usual_opacity());
    }

    #[test]
    fn an_older_file_gets_the_usual_rest_and_only_system_follows_the_system() {
        let older: LookSettings = serde_json::from_str(r#"{ "shade": "system" }"#).expect("older");
        assert_eq!(older.font_scale, 1.0);
        assert!(older.is_dark(true) && !older.is_dark(false));
        assert!(LookSettings::default().is_dark(false));
    }
}
