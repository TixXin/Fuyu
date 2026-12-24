pub fn round_half_up(value: f64) -> f64 {
    (value + 0.5).floor()
}

pub fn positive(value: Option<f64>, fallback: f64) -> f64 {
    value
        .filter(|value| value.is_finite() && *value > 0.0)
        .unwrap_or(fallback)
}
