#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dip {
    pub depth: f64,
    pub length: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Curve {
    Bezier(f64, f64, f64, f64),
    Spring {
        damping: f64,
    },
    Response {
        damping: f64,
        omega: f64,
        seconds: f64,
    },
    Landing {
        reach: f64,
        dips: &'static [Dip],
    },
}

pub const EASE_OUT: Curve = Curve::Bezier(0.22, 1.0, 0.36, 1.0);
pub const EASE_OUT_EXPO: Curve = Curve::Bezier(0.16, 1.0, 0.3, 1.0);
pub const EASE_IN_OUT: Curve = Curve::Bezier(0.4, 0.0, 0.2, 1.0);
pub const EASE: Curve = Curve::Bezier(0.25, 0.1, 0.25, 1.0);
pub const STANDARD: Curve = Curve::Bezier(0.2, 0.8, 0.2, 1.0);
pub const OVERSHOOT: Curve = Curve::Bezier(0.34, 1.36, 0.5, 1.0);

const SETTLED_LN: f64 = 6.907_755_278_982_137;

fn bezier_axis(first: f64, second: f64, at: f64) -> f64 {
    let rest = 1.0 - at;
    3.0 * rest * rest * at * first + 3.0 * rest * at * at * second + at * at * at
}

fn bezier(x1: f64, y1: f64, x2: f64, y2: f64, time: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..32 {
        let middle = (low + high) / 2.0;
        if bezier_axis(x1, x2, middle) < time {
            low = middle;
        } else {
            high = middle;
        }
    }
    bezier_axis(y1, y2, (low + high) / 2.0)
}

fn response(damping: f64, omega: f64, seconds: f64) -> f64 {
    if damping >= 1.0 {
        return 1.0 - (1.0 + omega * seconds) * (-omega * seconds).exp();
    }
    let swing = omega * (1.0 - damping * damping).sqrt();
    let decay = (-damping * omega * seconds).exp();
    let phase = swing * seconds;
    1.0 - decay * (phase.cos() + damping * omega / swing * phase.sin())
}

fn landing(reach: f64, dips: &[Dip], time: f64) -> f64 {
    if time < reach {
        let part = time / reach;
        return part * (1.6 - 0.6 * part);
    }
    let mut start = reach;
    for dip in dips {
        if time < start + dip.length {
            let part = (time - start) / dip.length;
            return 1.0 - dip.depth * 4.0 * part * (1.0 - part);
        }
        start += dip.length;
    }
    1.0
}

impl Curve {
    pub fn at(self, time: f64) -> f64 {
        if time <= 0.0 {
            return 0.0;
        }
        if time >= 1.0 {
            return 1.0;
        }
        match self {
            Self::Bezier(x1, y1, x2, y2) => bezier(x1, y1, x2, y2, time),
            Self::Spring { damping } => response(damping, SETTLED_LN / damping, time),
            Self::Response {
                damping,
                omega,
                seconds,
            } => response(damping, omega, time * seconds),
            Self::Landing { reach, dips } => landing(reach, dips, time),
        }
    }
}
