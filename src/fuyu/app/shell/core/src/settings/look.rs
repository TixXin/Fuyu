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

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LookSettings {
    pub shade: Shade,
    pub accent: Option<u32>,
    pub base: Option<u32>,
    pub ink: Option<u32>,
    pub font: Option<String>,
    pub font_scale: f64,
}

impl Default for LookSettings {
    fn default() -> Self {
        Self {
            shade: Shade::Dark,
            accent: None,
            base: None,
            ink: None,
            font: None,
            font_scale: 1.0,
        }
    }
}

impl LookSettings {
    pub fn cleaned(self) -> Self {
        let color = |color: Option<u32>| color.filter(|color| *color <= WHITE);
        let font = self.font.map(|font| font.trim().to_owned());
        let (least, most) = FONT_SCALE_RANGE;
        Self {
            shade: self.shade,
            accent: color(self.accent),
            base: color(self.base),
            ink: color(self.ink),
            font: font.filter(|font| !font.is_empty()),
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
    fn an_older_file_gets_the_usual_rest_and_only_system_follows_the_system() {
        let older: LookSettings = serde_json::from_str(r#"{ "shade": "system" }"#).expect("older");
        assert_eq!(older.font_scale, 1.0);
        assert!(older.is_dark(true) && !older.is_dark(false));
        assert!(LookSettings::default().is_dark(false));
    }
}
