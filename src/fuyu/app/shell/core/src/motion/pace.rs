use serde::{Deserialize, Serialize};

use super::curve::{Curve, EASE_IN_OUT, EASE_OUT, EASE_OUT_EXPO, OVERSHOOT};

pub const BEND_LOW: f64 = -0.4;
pub const BEND_HIGH: f64 = 1.4;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pace {
    #[default]
    Preset,
    Even,
    EaseOut,
    EaseInOut,
    LongTail,
    Overshoot,
    Custom,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bend(pub [f64; 4]);

impl Default for Bend {
    fn default() -> Self {
        Self([0.22, 1.0, 0.36, 1.0])
    }
}

impl Bend {
    pub fn cleaned(self) -> Self {
        let usual = Self::default().0;
        Self(std::array::from_fn(|at| {
            let (low, high) = if at % 2 == 0 { (0.0, 1.0) } else { (BEND_LOW, BEND_HIGH) };
            let value = self.0[at];
            if value.is_finite() { value.clamp(low, high) } else { usual[at] }
        }))
    }

    pub fn read(text: &str) -> Option<Self> {
        let numbers: Vec<f64> = text.split([',', ' ']).filter(|part| !part.is_empty()).map(str::parse).collect::<Result<_, _>>().ok()?;
        let numbers: [f64; 4] = numbers.try_into().ok()?;
        numbers.iter().all(|value| value.is_finite()).then(|| Self(numbers).cleaned())
    }

    pub fn written(self) -> String {
        self.0.map(|value| value.to_string()).join(", ")
    }
}

impl Pace {
    pub fn curve(self, bend: Bend) -> Option<Curve> {
        Some(match self {
            Self::Preset => return None,
            Self::Even => Curve::Bezier(0.0, 0.0, 1.0, 1.0),
            Self::EaseOut => EASE_OUT,
            Self::EaseInOut => EASE_IN_OUT,
            Self::LongTail => EASE_OUT_EXPO,
            Self::Overshoot => OVERSHOOT,
            Self::Custom => {
                let [x1, y1, x2, y2] = bend.cleaned().0;
                Curve::Bezier(x1, y1, x2, y2)
            }
        })
    }
}
