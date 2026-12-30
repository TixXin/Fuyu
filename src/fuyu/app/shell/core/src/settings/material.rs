use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Material {
    #[default]
    Solid,
    Clear,
    Matte,
    Frosted,
    Liquid,
}

impl Material {
    pub const ALL: [Self; 5] = [Self::Solid, Self::Clear, Self::Matte, Self::Frosted, Self::Liquid];

    pub fn id(self) -> &'static str {
        match self {
            Self::Solid => "solid",
            Self::Clear => "clear",
            Self::Matte => "matte",
            Self::Frosted => "frosted",
            Self::Liquid => "liquid",
        }
    }

    pub fn usual_opacity(self) -> f64 {
        match self {
            Self::Solid => 1.0,
            Self::Clear => 0.55,
            Self::Matte => 0.6,
            Self::Frosted => 0.5,
            Self::Liquid => 0.35,
        }
    }

    pub fn shows_windows(self) -> bool {
        matches!(self, Self::Frosted | Self::Liquid)
    }

    pub fn readable_ground(self, ground: f64, is_light: bool) -> f64 {
        if self == Self::Liquid && is_light { ground.mul_add(0.5, 0.5) } else { ground }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_liquid_glass_keeps_enough_ground_for_dark_words() {
        let usual = Material::Liquid.usual_opacity();
        assert!(Material::Liquid.readable_ground(usual, true) > 0.65);
        assert!(Material::Liquid.readable_ground(0.0, true) >= 0.5);
        assert_eq!(Material::Liquid.readable_ground(1.0, true), 1.0);
        assert_eq!(Material::Liquid.readable_ground(usual, false), usual);
        assert_eq!(Material::Frosted.readable_ground(0.5, true), 0.5);
    }
}
