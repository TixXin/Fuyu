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
}
