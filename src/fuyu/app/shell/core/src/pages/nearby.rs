use crate::open::linger::Bounds;

const COMES: f64 = 48.0;
const STAYS: f64 = 72.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Near {
    pub forward: bool,
    pub over: bool,
}

fn distance((x, y): (f64, f64), area: &Bounds) -> f64 {
    let across = (area.left - x).max(x - area.right).max(0.0);
    let along = (area.top - y).max(y - area.bottom).max(0.0);
    across.hypot(along)
}

pub fn near(at: (f64, f64), [previous, next]: &[Bounds; 2], before: Option<Near>) -> Option<Near> {
    let (back, ahead) = (distance(at, previous), distance(at, next));
    let forward = ahead < back;
    let away = back.min(ahead);
    let reach = if before.is_some_and(|before| before.forward == forward) { STAYS } else { COMES };
    (away <= reach).then_some(Near { forward, over: away == 0.0 })
}
