use super::bounce::Bounce;

const MAX_STEP_SECONDS: f64 = 1.0 / 60.0;
const MAX_ADVANCE_SECONDS: f64 = 4.0;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HoverEffect {
    #[default]
    Bounce,
    Near,
    Subtle,
    Bold,
    Drop,
    Touch,
    Still,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HoverShape {
    pub grow_x: f64,
    pub grow_y: f64,
    pub range: f64,
    pub response: f64,
    pub damping: f64,
}

impl HoverEffect {
    pub const ALL: [Self; 7] = [
        Self::Bounce,
        Self::Near,
        Self::Subtle,
        Self::Bold,
        Self::Drop,
        Self::Touch,
        Self::Still,
    ];

    pub fn from_name(name: &str) -> Self {
        match name {
            "near" => Self::Near,
            "subtle" => Self::Subtle,
            "bold" => Self::Bold,
            "drop" => Self::Drop,
            "touch" => Self::Touch,
            "none" => Self::Still,
            _ => Self::Bounce,
        }
    }

    pub fn shape(self, bounce: Bounce) -> Option<HoverShape> {
        let shape = |grow_x, grow_y, range, response, damping| {
            Some(HoverShape {
                grow_x,
                grow_y,
                range,
                response,
                damping,
            })
        };
        match self {
            Self::Bounce => shape(18.0, 2.0, 0.0, 0.24, bounce.damping(0.54, 0.0)),
            Self::Near => shape(20.0, 5.0, 70.0, 0.42, 1.0),
            Self::Subtle => shape(12.0, 3.0, 70.0, 0.42, 1.0),
            Self::Bold => shape(30.0, 8.0, 70.0, 0.55, 1.0),
            Self::Drop => shape(6.0, 6.0, 70.0, 0.42, 1.0),
            Self::Touch => shape(20.0, 5.0, 0.0, 0.42, 1.0),
            Self::Still => None,
        }
    }
}

impl HoverShape {
    pub fn nearness(&self, distance: f64) -> f64 {
        if self.range <= 0.0 {
            return if distance <= 0.0 { 1.0 } else { 0.0 };
        }
        let near = (1.0 - distance / self.range).clamp(0.0, 1.0);
        near * near * (3.0 - 2.0 * near)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct HoverSpring {
    pub value: f64,
    pub velocity: f64,
}

impl HoverSpring {
    pub fn advance(&mut self, target: f64, seconds: f64, shape: &HoverShape) {
        if !target.is_finite()
            || !seconds.is_finite()
            || seconds <= 0.0
            || !shape.response.is_finite()
            || shape.response <= 0.0
            || !shape.damping.is_finite()
        {
            return;
        }
        let omega = std::f64::consts::TAU / shape.response;
        let mut left = seconds.min(MAX_ADVANCE_SECONDS);
        while left > 0.0 {
            let step = left.min(MAX_STEP_SECONDS);
            let pull = omega * omega * (target - self.value);
            let drag = 2.0 * shape.damping * omega * self.velocity;
            self.velocity += (pull - drag) * step;
            self.value += self.velocity * step;
            left -= step;
        }
    }

    pub fn settled(&self, target: f64) -> bool {
        (self.value - target).abs() < 0.001 && self.velocity.abs() < 0.01
    }
}
