pub const ARRIVES_MS: f64 = 760.0;
pub const LEAVES_MS: f64 = 320.0;
const SWAYS_MS: f64 = 1_700.0;
pub const STILL_AFTER_MS: f64 = ARRIVES_MS + SWAYS_MS;
const BEATS: f64 = 2.0;
const LAG: f64 = 0.12;
const LIFT: f64 = 3.0;
const BOB: f64 = 0.1;
const DAMPING: f64 = 5.2;
const SWING: f64 = 7.6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Pose {
    pub out: f32,
    pub lift: [f32; 4],
}

fn arrival(share: f64) -> f64 {
    if share >= 1.0 { 1.0 } else { 1.0 - (-DAMPING * share).exp() * (SWING * share).cos() }
}

pub fn pose(since_ms: f64, leaving_ms: Option<f64>) -> Pose {
    if let Some(leaving) = leaving_ms {
        let share = (leaving / LEAVES_MS).clamp(0.0, 1.0);
        return Pose { out: (1.0 - share * share) as f32, lift: [0.0; 4] };
    }
    let since = since_ms.max(0.0);
    if since < ARRIVES_MS {
        return Pose { out: arrival(since / ARRIVES_MS) as f32, lift: [0.0; 4] };
    }
    let share = (since - ARRIVES_MS) / SWAYS_MS;
    if share >= 1.0 {
        return Pose { out: 1.0, lift: [0.0; 4] };
    }
    let wave = |at: f64| (at.clamp(0.0, 1.0) * BEATS * std::f64::consts::PI).sin().powi(2);
    let lift = std::array::from_fn(|lobe| {
        let late = LAG * lobe as f64;
        (LIFT * wave((share - late) / (1.0 - 3.0 * LAG))) as f32
    });
    Pose { out: (1.0 + BOB * wave(share)) as f32, lift }
}
