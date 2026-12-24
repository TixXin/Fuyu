#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Length {
    pub ms: f64,
    pub delay: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Lengths {
    pub width: Length,
    pub height: Length,
    pub radius: Length,
    pub enter: Length,
    pub leave_ms: f64,
    pub bloom_ms: f64,
    pub rebound_ms: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Calm {
    pub open_ms: f64,
    pub close_ms: f64,
    pub enter_ms: f64,
    pub leave_ms: f64,
}
