use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Bounce {
    Subtle,
    #[default]
    Regular,
    Bouncy,
}

impl Bounce {
    pub const ALL: [Self; 3] = [Self::Subtle, Self::Regular, Self::Bouncy];

    pub fn from_name(name: &str) -> Self {
        match name {
            "subtle" => Self::Subtle,
            "bouncy" => Self::Bouncy,
            _ => Self::Regular,
        }
    }

    pub fn damping(self, damping: f64, floor: f64) -> f64 {
        let factor = match self {
            Self::Subtle => 1.25,
            Self::Regular => 1.0,
            Self::Bouncy => 0.8,
        };
        (damping * factor).max(floor).min(1.0)
    }
}
