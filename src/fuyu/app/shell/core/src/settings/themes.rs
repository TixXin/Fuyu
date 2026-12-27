use super::{Face, LookSettings, Shade};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Preset {
    pub id: &'static str,
    pub name: (&'static str, &'static str),
    pub shade: Shade,
    pub face: Face,
    pub radius: f64,
    pub base: Option<u32>,
    pub accent: Option<u32>,
}

const fn dark(id: &'static str, name: (&'static str, &'static str), face: Face, radius: f64, base: u32, accent: u32) -> Preset {
    Preset { id, name, shade: Shade::Dark, face, radius, base: Some(base), accent: Some(accent) }
}

const fn light(id: &'static str, name: (&'static str, &'static str), face: Face, radius: f64, base: u32, accent: u32) -> Preset {
    Preset { shade: Shade::Light, ..dark(id, name, face, radius, base, accent) }
}

pub const PRESETS: [Preset; 12] = [
    Preset { id: "obsidian", name: ("曜石默认", "Obsidian"), shade: Shade::Dark, face: Face::Usual, radius: 24.0, base: None, accent: None },
    light("chalk", ("素灰陶瓷", "Swiss Chalk"), Face::Usual, 18.0, 0xe6_e8ec, 0xc8_431b),
    light("frost", ("透冰磨砂", "Arctic Frost"), Face::Usual, 26.0, 0xf4_f8fd, 0x03_649e),
    light("paper", ("暖纸书页", "Warm Paper"), Face::Serif, 20.0, 0xf6_efe2, 0xb8_4f1d),
    dark("indigo", ("午夜星蓝", "Midnight Indigo"), Face::Rounded, 30.0, 0x0d_182e, 0x5e_b4ff),
    dark("pixel", ("复古像素", "Retro Pixel"), Face::Pixel, 16.0, 0x0c_130f, 0x6c_ff6b),
    dark("aurora", ("流彩极光", "Liquid Aurora"), Face::Rounded, 32.0, 0x0a_1320, 0x6c_e5ff),
    dark("terminal", ("极客终端", "Mono Terminal"), Face::Mono, 16.0, 0x12_1520, 0x7a_a2f7),
    dark("vinyl", ("黑胶琥珀", "Amber Vinyl"), Face::Serif, 22.0, 0x15_100d, 0xf5_b041),
    light("sakura", ("樱雾云朵", "Sakura Cloud"), Face::Rounded, 34.0, 0xfc_f0f5, 0xc2_2764),
    dark("moss", ("松林苔藓", "Moss Forest"), Face::Usual, 26.0, 0x0f_1c16, 0x57_d996),
    light("mica", ("云母浅霜", "Mica Studio"), Face::Usual, 24.0, 0xf4_f6f9, 0x22_67cc),
];

impl LookSettings {
    pub fn wear(&mut self, preset: &Preset) {
        self.shade = preset.shade;
        self.accent_from_system = false;
        self.accent = preset.accent;
        self.base = preset.base;
        self.ink = None;
        self.face = preset.face;
        self.font = None;
    }

    pub fn wears(&self, preset: &Preset, radius: f64) -> bool {
        let mut other = self.clone();
        other.wear(preset);
        other == *self && (radius - preset.radius).abs() < 0.5
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_worn_preset_is_recognized_and_keeps_what_it_does_not_name() {
        for preset in &PRESETS {
            let mut look = LookSettings { font_scale: 1.1, opacity: 0.8, ..LookSettings::default() };
            look.wear(preset);
            assert!(look.wears(preset, preset.radius), "{}", preset.id);
            assert!((look.font_scale - 1.1).abs() < f64::EPSILON);
            assert_eq!(PRESETS.iter().filter(|one| look.wears(one, preset.radius)).count(), 1);
        }
    }
}
