pub const RISES_MS: f64 = 120_000.0;
const STEPS: f64 = 20.0;
const URGENT: f64 = 0.75;

pub fn level(expires_at: f64, now: f64) -> Option<f64> {
    let left = expires_at - now;
    if !left.is_finite() || left > RISES_MS {
        return None;
    }
    let step = ((1.0 - left / RISES_MS) * STEPS + 1e-6).floor() + 1.0;
    Some((step / STEPS).clamp(0.0, 1.0))
}

pub fn next_change(expires_at: f64, now: f64) -> Option<f64> {
    if !expires_at.is_finite() {
        return None;
    }
    match level(expires_at, now) {
        None => Some(expires_at - RISES_MS),
        Some(level) if level < 1.0 => Some(expires_at - RISES_MS * (1.0 - level)),
        Some(_) => None,
    }
}

pub fn is_urgent(level: f64) -> bool {
    level >= URGENT
}
