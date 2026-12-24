use super::{
    bounce::Bounce,
    curve::{Curve, Dip, EASE_IN_OUT, EASE_OUT, EASE_OUT_EXPO, OVERSHOOT},
    preset::{Direction, Preset, Timing, Track},
};

const OPEN_DIPS: [Dip; 2] = [dip(0.06, 0.24), dip(0.015, 0.16)];
const CLOSE_DIPS: [Dip; 2] = [dip(0.05, 0.24), dip(0.0125, 0.16)];
const SNAPPY_DIPS: [Dip; 1] = [dip(0.03, 0.2)];

const UNIFIED_OPEN_OMEGA: f64 = std::f64::consts::TAU / 0.5;
const UNIFIED_CLOSE_OMEGA: f64 = std::f64::consts::TAU / 0.3;

const fn dip(depth: f64, length: f64) -> Dip {
    Dip { depth, length }
}

const fn spring(damping: f64) -> Curve {
    Curve::Spring { damping }
}

const fn track(ms: f64, curve: Curve) -> Track {
    Track {
        ms,
        delay: 0.0,
        curve,
    }
}

const fn delayed(delay: f64, track: Track) -> Track {
    Track { delay, ..track }
}

const fn settling(damping: f64, omega: f64, ms: f64) -> Track {
    track(
        ms,
        Curve::Response {
            damping,
            omega,
            seconds: ms / 1000.0,
        },
    )
}

const fn build(shape: [Track; 3], enter: (f64, f64), leave_ms: f64, bloom_ms: f64) -> Timing {
    let [width, height, radius] = shape;
    Timing {
        width,
        height,
        radius,
        enter_ms: enter.0,
        enter_delay: enter.1,
        leave_ms,
        bloom_ms,
    }
}

fn settle_ms(damping: f64, omega: f64, cap: f64) -> f64 {
    ((620.0 / (damping * omega)).ceil() * 10.0).min(cap)
}

fn pop(bounce: Bounce, direction: Direction) -> Timing {
    match direction {
        Direction::Open => {
            let width = bounce.damping(0.6, 0.0);
            let height = bounce.damping(0.66, 0.62);
            let tall = settling(height, 16.5, settle_ms(height, 16.5, 530.0));
            build(
                [
                    settling(width, 19.5, settle_ms(width, 19.5, 680.0)),
                    delayed(30.0, tall),
                    tall,
                ],
                (220.0, 20.0),
                60.0,
                360.0,
            )
        }
        Direction::Close => {
            let damping = bounce.damping(1.0, 0.0);
            let shell = settling(damping, 21.5, 400.0);
            let wait = if damping < 1.0 { 260.0 } else { 200.0 };
            build(
                [shell, delayed(18.0, shell), shell],
                (60.0, wait),
                60.0,
                300.0,
            )
        }
    }
}

pub fn timing(preset: Preset, bounce: Bounce, direction: Direction) -> Timing {
    use Direction::{Close, Open};
    let all = |ms, curve| [track(ms, curve); 3];
    let shell = |width, height, radius| [width, height, radius];
    match (preset, direction) {
        (Preset::Pop, _) => pop(bounce, direction),
        (Preset::Unified, Open) => {
            let wide = settling(0.6, UNIFIED_OPEN_OMEGA, 560.0);
            let tall = settling(0.64, UNIFIED_OPEN_OMEGA, 560.0);
            build(shell(wide, tall, wide), (300.0, 0.0), 60.0, 360.0)
        }
        (Preset::Unified, Close) => {
            let wide = settling(0.8, UNIFIED_CLOSE_OMEGA, 400.0);
            let tall = settling(0.9, UNIFIED_CLOSE_OMEGA, 400.0);
            build(shell(wide, tall, wide), (100.0, 200.0), 100.0, 300.0)
        }
        (Preset::Lively, Open) => build(
            shell(
                track(450.0, spring(0.53)),
                delayed(30.0, track(480.0, spring(0.75))),
                track(450.0, spring(0.6)),
            ),
            (110.0, 0.0),
            80.0,
            360.0,
        ),
        (Preset::Lively, Close) => build(
            shell(
                track(300.0, spring(0.9)),
                track(280.0, EASE_IN_OUT),
                track(280.0, EASE_IN_OUT),
            ),
            (120.0, 160.0),
            120.0,
            280.0,
        ),
        (Preset::Spring, _) => {
            let shape = shell(
                track(550.0, OVERSHOOT),
                track(500.0, EASE_OUT),
                track(450.0, EASE_OUT),
            );
            match direction {
                Open => build(shape, (250.0, 120.0), 120.0, 440.0),
                Close => build(shape, (250.0, 220.0), 250.0, 360.0),
            }
        }
        (Preset::Snappy, Open) => build(
            shell(
                track(340.0, spring(0.7)),
                track(
                    380.0,
                    Curve::Landing {
                        reach: 0.42,
                        dips: &SNAPPY_DIPS,
                    },
                ),
                track(340.0, spring(0.75)),
            ),
            (180.0, 60.0),
            100.0,
            300.0,
        ),
        (Preset::Snappy, Close) => build(
            shell(
                track(240.0, spring(0.85)),
                track(260.0, EASE_OUT),
                track(240.0, EASE_OUT),
            ),
            (100.0, 140.0),
            100.0,
            220.0,
        ),
        (Preset::Soft, Open) => build(all(480.0, spring(0.8)), (200.0, 140.0), 100.0, 400.0),
        (Preset::Soft, Close) => build(all(340.0, spring(0.85)), (140.0, 180.0), 140.0, 300.0),
        (Preset::Unfold, Open) => build(
            shell(
                track(300.0, EASE_OUT),
                delayed(90.0, track(380.0, EASE_OUT)),
                track(380.0, EASE_OUT),
            ),
            (200.0, 170.0),
            90.0,
            400.0,
        ),
        (Preset::Unfold, Close) => build(
            shell(
                delayed(120.0, track(260.0, EASE_OUT)),
                track(240.0, EASE_IN_OUT),
                track(260.0, EASE_OUT),
            ),
            (140.0, 300.0),
            140.0,
            300.0,
        ),
        (Preset::Smooth, Open) => build(all(560.0, EASE_OUT_EXPO), (260.0, 160.0), 120.0, 440.0),
        (Preset::Smooth, Close) => build(
            shell(
                track(400.0, EASE_OUT_EXPO),
                track(380.0, EASE_OUT_EXPO),
                track(340.0, EASE_OUT_EXPO),
            ),
            (120.0, 100.0),
            120.0,
            360.0,
        ),
        (Preset::Fast, Open) => build(
            shell(
                track(280.0, EASE_OUT),
                track(260.0, EASE_OUT),
                track(240.0, EASE_OUT),
            ),
            (160.0, 40.0),
            100.0,
            240.0,
        ),
        (Preset::Fast, Close) => build(
            shell(
                track(200.0, EASE_OUT),
                track(200.0, EASE_OUT),
                track(180.0, EASE_OUT),
            ),
            (100.0, 50.0),
            100.0,
            200.0,
        ),
        (Preset::Bouncy, Open) => build(
            shell(
                track(680.0, spring(0.55)),
                track(
                    560.0,
                    Curve::Landing {
                        reach: 0.5,
                        dips: &OPEN_DIPS,
                    },
                ),
                track(578.0, spring(0.5)),
            ),
            (250.0, 160.0),
            120.0,
            440.0,
        ),
        (Preset::Bouncy, Close) => build(
            shell(
                track(600.0, spring(0.64)),
                track(
                    540.0,
                    Curve::Landing {
                        reach: 0.42,
                        dips: &CLOSE_DIPS,
                    },
                ),
                track(510.0, spring(0.55)),
            ),
            (200.0, 287.0),
            200.0,
            360.0,
        ),
        (Preset::Still, _) => build(all(0.0, EASE_OUT), (0.0, 0.0), 0.0, 0.0),
    }
}
