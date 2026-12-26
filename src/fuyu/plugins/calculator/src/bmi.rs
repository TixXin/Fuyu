#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BmiStandard {
    #[default]
    Cn,
    Who,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BmiLevel {
    Under,
    Normal,
    Over,
    Obese,
}

impl BmiStandard {
    pub const fn id(self) -> &'static str {
        match self {
            Self::Cn => "cn",
            Self::Who => "who",
        }
    }

    pub fn from_id(id: &str) -> Self {
        if id == "who" { Self::Who } else { Self::Cn }
    }

    pub const fn limits(self) -> [f64; 3] {
        match self {
            Self::Cn => [18.5, 24.0, 28.0],
            Self::Who => [18.5, 25.0, 30.0],
        }
    }
}

impl BmiLevel {
    pub const fn text_key(self) -> &'static str {
        match self {
            Self::Under => "bmi.under",
            Self::Normal => "bmi.normal",
            Self::Over => "bmi.over",
            Self::Obese => "bmi.obese",
        }
    }
}

pub fn bmi_of(height_cm: f64, weight_kg: f64) -> Option<f64> {
    if !height_cm.is_finite() || !weight_kg.is_finite() || height_cm <= 0.0 || weight_kg <= 0.0 {
        return None;
    }
    let meters = height_cm / 100.0;
    Some(weight_kg / (meters * meters))
}

pub fn bmi_level(bmi: f64, standard: BmiStandard) -> BmiLevel {
    let [under, over, obese] = standard.limits();
    if bmi < under {
        BmiLevel::Under
    } else if bmi < over {
        BmiLevel::Normal
    } else if bmi < obese {
        BmiLevel::Over
    } else {
        BmiLevel::Obese
    }
}

pub fn healthy_range(height_cm: f64, standard: BmiStandard) -> (f64, f64) {
    let meters = height_cm / 100.0;
    let sq = meters * meters;
    let [under, over, _] = standard.limits();
    (under * sq, over * sq)
}
