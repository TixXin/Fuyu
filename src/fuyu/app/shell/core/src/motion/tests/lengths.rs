use crate::motion::{
    lengths::{Calm, Length, Lengths},
    preset::{Direction, MotionSettings, Preset, Timing},
};

pub const CALM: Calm = Calm {
    open_ms: 240.0,
    close_ms: 160.0,
    enter_ms: 160.0,
    leave_ms: 120.0,
};

const fn length((ms, delay): (f64, f64)) -> Length {
    Length { ms, delay }
}

const fn build(parts: [(f64, f64); 4], leave_ms: f64, bloom_ms: f64) -> Lengths {
    let [width, height, radius, enter] = parts;
    Lengths {
        width: length(width),
        height: length(height),
        radius: length(radius),
        enter: length(enter),
        leave_ms,
        bloom_ms,
        rebound_ms: 0.0,
    }
}

pub fn lengths(preset: Preset, direction: Direction) -> Lengths {
    use Direction::{Close, Open};
    match (preset, direction) {
        (Preset::Unified, Open) => build(
            [(560.0, 0.0), (560.0, 0.0), (560.0, 0.0), (300.0, 0.0)],
            60.0,
            360.0,
        ),
        (Preset::Unified, Close) => build(
            [(400.0, 0.0), (400.0, 0.0), (400.0, 0.0), (100.0, 200.0)],
            100.0,
            300.0,
        ),
        (Preset::Pop, Open) => build(
            [(680.0, 0.0), (530.0, 30.0), (530.0, 0.0), (220.0, 20.0)],
            60.0,
            360.0,
        ),
        (Preset::Pop, Close) => Lengths {
            rebound_ms: 60.0,
            ..build(
                [(400.0, 0.0), (400.0, 18.0), (400.0, 0.0), (60.0, 200.0)],
                60.0,
                300.0,
            )
        },
        (Preset::Lively, Open) => build(
            [(450.0, 0.0), (480.0, 30.0), (450.0, 0.0), (110.0, 0.0)],
            80.0,
            360.0,
        ),
        (Preset::Lively, Close) => build(
            [(300.0, 0.0), (280.0, 0.0), (280.0, 0.0), (120.0, 160.0)],
            120.0,
            280.0,
        ),
        (Preset::Spring, Open) => build(
            [(550.0, 0.0), (500.0, 0.0), (450.0, 0.0), (250.0, 120.0)],
            120.0,
            440.0,
        ),
        (Preset::Spring, Close) => build(
            [(550.0, 0.0), (500.0, 0.0), (450.0, 0.0), (250.0, 220.0)],
            250.0,
            360.0,
        ),
        (Preset::Snappy, Open) => build(
            [(340.0, 0.0), (380.0, 0.0), (340.0, 0.0), (180.0, 60.0)],
            100.0,
            300.0,
        ),
        (Preset::Snappy, Close) => build(
            [(240.0, 0.0), (260.0, 0.0), (240.0, 0.0), (100.0, 140.0)],
            100.0,
            220.0,
        ),
        (Preset::Soft, Open) => build(
            [(480.0, 0.0), (480.0, 0.0), (480.0, 0.0), (200.0, 140.0)],
            100.0,
            400.0,
        ),
        (Preset::Soft, Close) => build(
            [(340.0, 0.0), (340.0, 0.0), (340.0, 0.0), (140.0, 180.0)],
            140.0,
            300.0,
        ),
        (Preset::Unfold, Open) => build(
            [(300.0, 0.0), (380.0, 90.0), (380.0, 0.0), (200.0, 170.0)],
            90.0,
            400.0,
        ),
        (Preset::Unfold, Close) => build(
            [(260.0, 120.0), (240.0, 0.0), (260.0, 0.0), (140.0, 300.0)],
            140.0,
            300.0,
        ),
        (Preset::Smooth, Open) => build(
            [(560.0, 0.0), (560.0, 0.0), (560.0, 0.0), (260.0, 160.0)],
            120.0,
            440.0,
        ),
        (Preset::Smooth, Close) => build(
            [(400.0, 0.0), (380.0, 0.0), (340.0, 0.0), (120.0, 100.0)],
            120.0,
            360.0,
        ),
        (Preset::Fast, Open) => build(
            [(280.0, 0.0), (260.0, 0.0), (240.0, 0.0), (160.0, 40.0)],
            100.0,
            240.0,
        ),
        (Preset::Fast, Close) => build(
            [(200.0, 0.0), (200.0, 0.0), (180.0, 0.0), (100.0, 50.0)],
            100.0,
            200.0,
        ),
        (Preset::Bouncy, Open) => build(
            [(680.0, 0.0), (560.0, 0.0), (578.0, 0.0), (250.0, 160.0)],
            120.0,
            440.0,
        ),
        (Preset::Bouncy, Close) => build(
            [(600.0, 0.0), (540.0, 0.0), (510.0, 0.0), (200.0, 287.0)],
            200.0,
            360.0,
        ),
        (Preset::Still, _) => Lengths::default(),
    }
}

pub fn timed(settings: MotionSettings, direction: Direction) -> Timing {
    settings.timing(direction, &lengths(settings.preset, direction), &CALM)
}
