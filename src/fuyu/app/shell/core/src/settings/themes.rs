use super::{LookSettings, Shade};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub id: &'static str,
    pub name: (&'static str, &'static str),
    pub shade: Shade,
    pub base: Option<u32>,
    pub accent: Option<u32>,
}

const fn dark(id: &'static str, name: (&'static str, &'static str), base: u32, accent: u32) -> Preset {
    Preset { id, name, shade: Shade::Dark, base: Some(base), accent: Some(accent) }
}

const fn light(id: &'static str, name: (&'static str, &'static str), base: u32, accent: u32) -> Preset {
    Preset { shade: Shade::Light, ..dark(id, name, base, accent) }
}

pub const PRESETS: [Preset; 12] = [
    Preset { id: "obsidian", name: ("曜石", "Obsidian"), shade: Shade::Dark, base: None, accent: None },
    light("chalk", ("素灰陶瓷", "Swiss Chalk"), 0xe6_e8ec, 0xc8_431b),
    light("frost", ("透冰", "Arctic Frost"), 0xf4_f8fd, 0x03_649e),
    light("paper", ("暖纸书页", "Warm Paper"), 0xf6_efe2, 0xb8_4f1d),
    dark("indigo", ("午夜星蓝", "Midnight Indigo"), 0x0d_182e, 0x5e_b4ff),
    dark("pixel", ("复古像素", "Retro Pixel"), 0x0c_130f, 0x6c_ff6b),
    dark("aurora", ("极光", "Aurora"), 0x0a_1320, 0x6c_e5ff),
    dark("terminal", ("极客终端", "Mono Terminal"), 0x12_1520, 0x7a_a2f7),
    dark("vinyl", ("黑胶琥珀", "Amber Vinyl"), 0x15_100d, 0xf5_b041),
    light("sakura", ("樱雾云朵", "Sakura Cloud"), 0xfc_f0f5, 0xc2_2764),
    dark("moss", ("松林苔藓", "Moss Forest"), 0x0f_1c16, 0x57_d996),
    light("mica", ("浅霜", "Light Frost"), 0xf4_f6f9, 0x22_67cc),
];

impl LookSettings {
    pub fn wear(&mut self, preset: &Preset) {
        self.shade = preset.shade;
        self.accent_from_system = false;
        self.accent = preset.accent;
        self.base = preset.base;
        self.ink = None;
    }

    pub fn wears(&self, preset: &Preset) -> bool {
        let mut other = self.clone();
        other.wear(preset);
        other == *self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Face;

    #[test]
    fn a_worn_preset_is_recognized_and_keeps_what_it_does_not_name() {
        for preset in &PRESETS {
            let mut look = LookSettings { font_scale: 1.1, opacity: 0.8, face: Face::Serif, ..LookSettings::default() };
            look.wear(preset);
            assert!(look.wears(preset), "{}", preset.id);
            assert!((look.font_scale - 1.1).abs() < f64::EPSILON);
            assert_eq!(look.face, Face::Serif);
            assert_eq!(PRESETS.iter().filter(|one| look.wears(one)).count(), 1);
        }
    }
}
