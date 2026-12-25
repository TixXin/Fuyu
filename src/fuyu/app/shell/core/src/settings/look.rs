use serde::{Deserialize, Serialize};

use super::within;

pub const FONT_SCALE_RANGE: (f64, f64) = (0.85, 1.25);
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
        }
    }
}

impl LookSettings {
    pub fn cleaned(self) -> Self {
        let color = |color: Option<u32>| color.filter(|color| *color <= WHITE);
        let named = |name: Option<String>| {
            name.map(|name| name.trim().to_owned())
                .filter(|name| !name.is_empty())
        };
        let (least, most) = FONT_SCALE_RANGE;
        Self {
            shade: self.shade,
            accent_from_system: self.accent_from_system,
            accent: color(self.accent),
            base: color(self.base),
            ink: color(self.ink),
            face: self.face,
            font: named(self.font),
            custom_font: named(self.custom_font),
            font_scale: within(self.font_scale, 1.0, least, most),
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
    fn an_older_file_gets_the_usual_rest_and_only_system_follows_the_system() {
        let older: LookSettings = serde_json::from_str(r#"{ "shade": "system" }"#).expect("older");
        assert_eq!(older.font_scale, 1.0);
        assert!(older.is_dark(true) && !older.is_dark(false));
        assert!(LookSettings::default().is_dark(false));
    }
}
