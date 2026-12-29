use serde::{Deserialize, Serialize};

use super::LookSettings;

pub const FADE_START_RANGE: (f64, f64) = (0.0, 0.9);
pub const FADE_END_RANGE: (f64, f64) = (0.1, 1.0);
pub const FADE_FLOOR_RANGE: (f64, f64) = (0.0, 1.0);
const LEAST: f64 = 0.05;
const STEPS: u32 = 8;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FadeCurve {
    #[default]
    Smooth,
    Even,
    Late,
    Early,
}

impl FadeCurve {
    fn at(self, part: f64) -> f64 {
        match self {
            Self::Smooth => part * part * 2.0_f64.mul_add(-part, 3.0),
            Self::Even => part,
            Self::Late => part * part,
            Self::Early => (1.0 - part).mul_add(-(1.0 - part), 1.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum FadeToward {
    #[default]
    Auto,
    Down,
    Up,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    pub start: f64,
    pub end: f64,
    pub floor: f64,
    pub curve: FadeCurve,
    pub toward: FadeToward,
    pub color: Option<u32>,
    pub bar: bool,
}

impl Fade {
    pub fn stops(&self) -> Vec<(f64, f64)> {
        let start = self.start.min(1.0 - LEAST);
        let end = self.end.clamp(start + LEAST, 1.0);
        let mut stops = vec![(0.0, 0.0)];
        stops.extend((0..=STEPS).map(|step| {
            let part = f64::from(step) / f64::from(STEPS);
            ((end - start).mul_add(part, start), self.curve.at(part))
        }));
        stops.push((1.0, 1.0));
        stops
    }

    pub fn opacity(&self, faded: f64) -> f64 {
        (1.0 - self.floor).mul_add(-faded, 1.0)
    }

    pub fn goes_up(&self, sits_at_the_bottom: bool) -> bool {
        match self.toward {
            FadeToward::Auto => sits_at_the_bottom,
            FadeToward::Down => false,
            FadeToward::Up => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FadePreset {
    Off,
    Light,
    Medium,
    Airy,
    Sheer,
}

impl FadePreset {
    pub const ALL: [Self; 5] = [Self::Off, Self::Light, Self::Medium, Self::Airy, Self::Sheer];

    pub fn id(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Light => "light",
            Self::Medium => "medium",
            Self::Airy => "airy",
            Self::Sheer => "sheer",
        }
    }

    fn shape(self) -> Option<(f64, f64, f64, FadeCurve)> {
        match self {
            Self::Off => None,
            Self::Light => Some((0.6, 1.0, 0.7, FadeCurve::Smooth)),
            Self::Medium => Some((0.45, 0.95, 0.4, FadeCurve::Smooth)),
            Self::Airy => Some((0.35, 0.9, 0.15, FadeCurve::Early)),
            Self::Sheer => Some((0.25, 0.85, 0.0, FadeCurve::Early)),
        }
    }
}

impl LookSettings {
    pub fn fade_like(&mut self, preset: FadePreset) {
        self.fade = preset.shape().is_some();
        if let Some((start, end, floor, curve)) = preset.shape() {
            (self.fade_start, self.fade_end, self.fade_floor, self.fade_curve) = (start, end, floor, curve);
        }
    }

    pub fn fades_like(&self, preset: FadePreset) -> bool {
        let mut other = self.clone();
        other.fade_like(preset);
        other == *self
    }

    pub fn fading(&self) -> Option<Fade> {
        self.fade.then_some(Fade {
            start: self.fade_start,
            end: self.fade_end,
            floor: self.fade_floor,
            curve: self.fade_curve,
            toward: self.fade_toward,
            color: self.fade_color,
            bar: self.fade_bar,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::Material;

    #[test]
    fn a_fade_is_solid_at_the_edge_and_never_turns_back() {
        for curve in [FadeCurve::Smooth, FadeCurve::Even, FadeCurve::Late, FadeCurve::Early] {
            let fade = Fade { start: 0.9, end: 0.2, floor: 0.3, curve, toward: FadeToward::Auto, color: None, bar: false };
            let stops = fade.stops();
            assert_eq!((stops[0], stops[stops.len() - 1]), ((0.0, 0.0), (1.0, 1.0)));
            assert!(stops.windows(2).all(|pair| pair[0].0 <= pair[1].0 && pair[0].1 <= pair[1].1), "{curve:?}");
            assert!((fade.opacity(0.0) - 1.0).abs() < 1e-9 && (fade.opacity(1.0) - 0.3).abs() < 1e-9);
        }
    }

    #[test]
    fn a_solid_island_fades_into_frosted_glass_and_others_keep_their_material() {
        let mut look = LookSettings::default();
        look.fade_like(FadePreset::Medium);
        assert_eq!((look.see_through().material, look.see_through().ground), (Material::Frosted, 1.0));
        look.put_on(Material::Liquid);
        assert_eq!(look.see_through().material, Material::Liquid);
        assert!(look.fades_like(FadePreset::Medium) && !look.fades_like(FadePreset::Airy));
        look.fade_like(FadePreset::Off);
        assert_eq!((look.see_through().fade, look.fade_start), (None, 0.45));
    }
}
