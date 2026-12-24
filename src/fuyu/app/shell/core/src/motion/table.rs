use super::{
    bounce::Bounce,
    curve::{Curve, Dip, EASE_IN_OUT, EASE_OUT, EASE_OUT_EXPO, OVERSHOOT},
    lengths::{Length, Lengths},
    preset::{Direction, Preset, Timing, Track},
};

const OPEN_DIPS: [Dip; 2] = [dip(0.06, 0.24), dip(0.015, 0.16)];
const CLOSE_DIPS: [Dip; 2] = [dip(0.05, 0.24), dip(0.0125, 0.16)];
const SNAPPY_DIPS: [Dip; 1] = [dip(0.03, 0.2)];

const UNIFIED_OPEN_OMEGA: f64 = std::f64::consts::TAU / 0.5;
const UNIFIED_CLOSE_OMEGA: f64 = std::f64::consts::TAU / 0.3;
const POP_WIDTH_OMEGA: f64 = 19.5;
const POP_HEIGHT_OMEGA: f64 = 16.5;
const POP_CLOSE_OMEGA: f64 = 21.5;

const fn dip(depth: f64, length: f64) -> Dip {
    Dip { depth, length }
}

const fn spring(damping: f64) -> Curve {
    Curve::Spring { damping }
}

const fn landing(reach: f64, dips: &'static [Dip]) -> Curve {
    Curve::Landing { reach, dips }
}

fn settling(damping: f64, omega: f64, length: Length) -> Track {
    Track {
        ms: length.ms,
        delay: length.delay,
        curve: Curve::Response {
            damping,
            omega,
            seconds: length.ms / 1000.0,
        },
    }
}

fn settled(damping: f64, omega: f64, longest: Length) -> Track {
    let ms = ((620.0 / (damping * omega)).ceil() * 10.0).min(longest.ms);
    settling(damping, omega, Length { ms, ..longest })
}

fn pop(bounce: Bounce, direction: Direction, lengths: &Lengths) -> [Track; 3] {
    match direction {
        Direction::Open => {
            let width = bounce.damping(0.6, 0.0);
            let height = bounce.damping(0.66, 0.62);
            [
                settled(width, POP_WIDTH_OMEGA, lengths.width),
                settled(height, POP_HEIGHT_OMEGA, lengths.height),
                settled(height, POP_HEIGHT_OMEGA, lengths.radius),
            ]
        }
        Direction::Close => {
            let damping = pop_close_damping(bounce);
            [lengths.width, lengths.height, lengths.radius]
                .map(|length| settling(damping, POP_CLOSE_OMEGA, length))
        }
    }
}

fn pop_close_damping(bounce: Bounce) -> f64 {
    bounce.damping(1.0, 0.0)
}

fn rebounds(preset: Preset, bounce: Bounce, direction: Direction) -> bool {
    preset == Preset::Pop && direction == Direction::Close && pop_close_damping(bounce) < 1.0
}

fn curves(preset: Preset, direction: Direction) -> [Curve; 3] {
    use Direction::{Close, Open};
    match (preset, direction) {
        (Preset::Lively, Open) => [spring(0.53), spring(0.75), spring(0.6)],
        (Preset::Lively, Close) => [spring(0.9), EASE_IN_OUT, EASE_IN_OUT],
        (Preset::Spring, _) => [OVERSHOOT, EASE_OUT, EASE_OUT],
        (Preset::Snappy, Open) => [spring(0.7), landing(0.42, &SNAPPY_DIPS), spring(0.75)],
        (Preset::Snappy, Close) => [spring(0.85), EASE_OUT, EASE_OUT],
        (Preset::Soft, Open) => [spring(0.8); 3],
        (Preset::Soft, Close) => [spring(0.85); 3],
        (Preset::Unfold, Close) => [EASE_OUT, EASE_IN_OUT, EASE_OUT],
        (Preset::Smooth, _) => [EASE_OUT_EXPO; 3],
        (Preset::Bouncy, Open) => [spring(0.55), landing(0.5, &OPEN_DIPS), spring(0.5)],
        (Preset::Bouncy, Close) => [spring(0.64), landing(0.42, &CLOSE_DIPS), spring(0.55)],
        _ => [EASE_OUT; 3],
    }
}

fn tracks(preset: Preset, bounce: Bounce, direction: Direction, lengths: &Lengths) -> [Track; 3] {
    let shell = [lengths.width, lengths.height, lengths.radius];
    let unified = |omega, dampings: [f64; 3]| {
        [0, 1, 2].map(|side| settling(dampings[side], omega, shell[side]))
    };
    match (preset, direction) {
        (Preset::Pop, _) => pop(bounce, direction, lengths),
        (Preset::Unified, Direction::Open) => unified(UNIFIED_OPEN_OMEGA, [0.6, 0.64, 0.6]),
        (Preset::Unified, Direction::Close) => unified(UNIFIED_CLOSE_OMEGA, [0.8, 0.9, 0.8]),
        _ => {
            let curves = curves(preset, direction);
            [0, 1, 2].map(|side| Track {
                ms: shell[side].ms,
                delay: shell[side].delay,
                curve: curves[side],
            })
        }
    }
}

pub fn timing(preset: Preset, bounce: Bounce, direction: Direction, lengths: &Lengths) -> Timing {
    let [width, height, radius] = tracks(preset, bounce, direction, lengths);
    let rebound = if rebounds(preset, bounce, direction) {
        lengths.rebound_ms
    } else {
        0.0
    };
    Timing {
        width,
        height,
        radius,
        enter_ms: lengths.enter.ms,
        enter_delay: lengths.enter.delay + rebound,
        leave_ms: lengths.leave_ms,
        bloom_ms: lengths.bloom_ms,
    }
}
