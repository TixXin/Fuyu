use super::lengths::{CALM, timed};
use crate::motion::{
    bounce::Bounce,
    curve::{Curve, EASE_OUT, OVERSHOOT},
    preset::{Direction, MotionSettings, Preset, Timing, Track, clamp_speed},
};
use crate::number::round_half_up;

const DIRECTIONS: [Direction; 2] = [Direction::Open, Direction::Close];
const PANEL_TRAVEL: f64 = 270.0;
const WINDOW_SPARE: f64 = 24.0;

fn motion(preset: Preset) -> MotionSettings {
    MotionSettings {
        preset,
        speed: 1.0,
        ..MotionSettings::default()
    }
}

fn open(preset: Preset) -> Timing {
    timed(motion(preset), Direction::Open)
}

fn close(preset: Preset) -> Timing {
    timed(motion(preset), Direction::Close)
}

fn reduced(preset: Preset, direction: Direction) -> Timing {
    let settings = MotionSettings {
        reduced: true,
        ..motion(preset)
    };
    timed(settings, direction)
}

fn points(track: Track) -> Vec<f64> {
    (0..=72)
        .map(|step| track.curve.at(f64::from(step) / 72.0))
        .collect()
}

fn peak(values: &[f64]) -> (usize, f64) {
    values
        .iter()
        .copied()
        .enumerate()
        .fold(
            (0, f64::MIN),
            |best, next| {
                if next.1 > best.1 { next } else { best }
            },
        )
}

fn lowest(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::MAX, f64::min)
}

fn turns(values: &[f64]) -> usize {
    values
        .windows(3)
        .filter(|part| (part[1] - part[0]) * (part[2] - part[1]) < 0.0)
        .count()
}

fn overshoots(curve: Curve) -> bool {
    !matches!(curve, Curve::Bezier(_, y1, _, y2) if y1 <= 1.0 && y2 <= 1.0)
}

fn tracks(timing: &Timing) -> [Track; 3] {
    [timing.width, timing.height, timing.radius]
}

#[test]
fn every_preset_ends_its_height_before_the_native_side_shrinks_the_window() {
    for preset in Preset::ALL {
        for direction in DIRECTIONS {
            let timing = timed(motion(preset), direction);
            assert!(
                timing.height.ms + timing.height.delay <= 560.0,
                "{preset:?} {direction:?}"
            );
        }
        let timing = open(preset);
        assert!(
            timing.enter_delay + timing.enter_ms <= timing.height.ms,
            "{preset:?} fade"
        );
    }
}

#[test]
fn spring_is_the_same_both_ways_while_smooth_and_fast_close_quicker_without_overshoot() {
    let (opening, closing) = (open(Preset::Spring), close(Preset::Spring));
    assert_eq!(tracks(&opening), tracks(&closing));
    assert_eq!(closing.leave_ms, 250.0);
    assert!(closing.enter_delay >= 200.0);
    for preset in [Preset::Smooth, Preset::Fast] {
        let (opening, closing) = (open(preset), close(preset));
        assert!(closing.width.ms < opening.width.ms && closing.height.ms < opening.height.ms);
        assert!(!overshoots(closing.width.curve));
    }
}

#[test]
fn bouncy_springs_out_swings_back_and_its_height_never_passes_its_end() {
    for direction in DIRECTIONS {
        let timing = timed(motion(Preset::Bouncy), direction);
        let width = points(timing.width);
        let (at, out) = peak(&width);
        assert!(out > 1.05 && out < 1.2, "{direction:?} {out}");
        let back = 1.0 - lowest(&width[at..]);
        assert!(back > 0.005 && back < 0.03, "{direction:?} {back}");
        let height = points(timing.height);
        assert!(peak(&height).1 <= 1.0 + 1e-9);
        assert!(turns(&height) >= 2);
        let landed = height
            .iter()
            .position(|value| *value > 0.9999)
            .expect("the height lands");
        assert!(1.0 - lowest(&height[landed..]) <= 0.07);
        assert_eq!((width[72], height[72]), (1.0, 1.0));
    }
    let closing = close(Preset::Bouncy);
    let (at, _) = peak(&points(closing.width));
    assert!(closing.enter_delay > at as f64 / 72.0 * closing.width.ms);
}

#[test]
fn reduce_motion_keeps_a_short_ease_out_without_bounce() {
    for preset in Preset::ALL {
        for direction in DIRECTIONS {
            let full = timed(motion(preset), direction);
            let calm = reduced(preset, direction);
            for (calm, full) in tracks(&calm).into_iter().zip(tracks(&full)) {
                assert!(!overshoots(calm.curve), "{preset:?} {direction:?}");
                assert!(calm.ms <= 240.0 && calm.ms <= full.ms);
                assert_eq!(calm.delay, 0.0);
            }
            assert!(calm.enter_ms <= 160.0);
            assert_eq!(calm.height.ms > 0.0, preset != Preset::Still);
        }
        let opening = reduced(preset, Direction::Open);
        assert!(opening.enter_delay >= 0.0);
        assert!(opening.enter_delay + opening.enter_ms <= opening.height.ms);
        assert!(reduced(preset, Direction::Close).height.ms <= opening.height.ms);
    }
    assert_eq!(
        reduced(Preset::Bouncy, Direction::Open).height.curve,
        EASE_OUT
    );
    assert_eq!(reduced(Preset::Still, Direction::Open).width.ms, 0.0);
    assert_eq!(close(Preset::Still).leave_ms, 0.0);
}

#[test]
fn the_spring_opening_keeps_its_numbers() {
    let timing = open(Preset::Spring);
    assert_eq!((timing.width.ms, timing.width.curve), (550.0, OVERSHOOT));
    assert_eq!(timing.height.ms, 500.0);
    assert_eq!(timing.enter_delay, 120.0);
    assert_eq!(timing.leave_ms, 120.0);
}

#[test]
fn a_new_island_opens_with_spring_and_a_saved_or_unknown_name_is_read() {
    assert_eq!(MotionSettings::default().preset, Preset::Spring);
    for name in ["", "wobble", "grow", "unified"] {
        assert_eq!(Preset::from_name(name), Preset::Unified);
    }
    assert_eq!(Preset::from_name("pop"), Preset::Pop);
    assert_eq!(Preset::from_name("lively"), Preset::Lively);
    assert_eq!(Preset::from_name("spring"), Preset::Spring);
    assert_eq!(Preset::from_name("fast"), Preset::Fast);
    assert_eq!(Preset::from_name("none"), Preset::Still);
}

#[test]
fn pop_springs_the_width_past_its_end_and_the_height_stays_inside_the_window() {
    let mut peaks = Vec::new();
    for bounce in Bounce::ALL {
        let settings = MotionSettings {
            bounce,
            ..motion(Preset::Pop)
        };
        let opening = timed(settings, Direction::Open);
        let closing = timed(settings, Direction::Close);
        let (width, height) = (points(opening.width), points(opening.height));
        peaks.push(peak(&width).1);
        assert!(opening.height.delay > 0.0);
        assert!(opening.height.ms + opening.height.delay <= 560.0);
        assert!(closing.height.ms + closing.height.delay <= 560.0);
        assert!(opening.enter_delay + opening.enter_ms <= opening.height.ms);
        assert!((peak(&height).1 - 1.0) * PANEL_TRAVEL <= WINDOW_SPARE);
        assert!(peak(&points(closing.height)).1 - 1.0 <= 0.02);
        assert!((width[71] - 1.0).abs() < 0.01 && (height[71] - 1.0).abs() < 0.01);
        assert!(closing.leave_ms <= 60.0);
    }
    assert!(peaks[0] > 1.0 && peaks[0] < 1.05, "{peaks:?}");
    assert!(peaks[1] > 1.07 && peaks[1] < 1.12, "{peaks:?}");
    assert!(peaks[2] > 1.14 && peaks[2] < 1.2, "{peaks:?}");
    assert_eq!(peak(&points(close(Preset::Pop).width)).1, 1.0);
    assert_eq!(peak(&points(close(Preset::Pop).height)).1, 1.0);
}

#[test]
fn bounce_strength_leaves_the_other_presets_and_reduced_motion_alone() {
    let bouncy = |preset, reduced| MotionSettings {
        bounce: Bounce::Bouncy,
        reduced,
        ..motion(preset)
    };
    for preset in Preset::ALL {
        for direction in DIRECTIONS {
            if preset != Preset::Pop {
                assert_eq!(
                    timed(bouncy(preset, false), direction),
                    timed(motion(preset), direction)
                );
            }
        }
    }
    let calm = timed(bouncy(Preset::Pop, true), Direction::Open);
    assert_eq!(calm.width.curve, EASE_OUT);
}

#[test]
fn an_unknown_bounce_strength_is_regular() {
    assert_eq!(Bounce::default(), Bounce::Regular);
    assert_eq!(Bounce::from_name("wild"), Bounce::Regular);
    assert_eq!(Bounce::from_name("subtle"), Bounce::Subtle);
    assert_eq!(Bounce::from_name("bouncy"), Bounce::Bouncy);
}

#[test]
fn unified_opens_on_a_soft_spring_and_closes_with_a_short_rebound() {
    let (opening, closing) = (open(Preset::Unified), close(Preset::Unified));
    for timing in [opening, closing] {
        assert_eq!(timing.width.ms, timing.height.ms);
        assert_eq!(timing.radius.ms, timing.height.ms);
        for track in tracks(&timing) {
            assert!((points(track)[71] - 1.0).abs() < 0.01);
        }
    }
    let (at, out) = peak(&points(opening.width));
    assert!(out > 1.08 && out < 1.11, "{out}");
    let peak_ms = at as f64 / 72.0 * opening.width.ms;
    assert!(peak_ms > 280.0 && peak_ms < 340.0, "{peak_ms}");
    assert!((peak(&points(opening.height)).1 - 1.0) * PANEL_TRAVEL <= WINDOW_SPARE);
    assert_eq!(opening.enter_delay, 0.0);
    assert!(closing.width.ms <= 400.0 && closing.width.ms < opening.width.ms);
    let dip = peak(&points(closing.width)).1 - 1.0;
    assert!(dip > 0.0 && dip <= 0.02, "{dip}");
    assert!(peak(&points(closing.height)).1 - 1.0 <= 0.005);
}

#[test]
fn motion_speed_scales_durations_and_delays_and_keeps_the_curves() {
    for preset in Preset::ALL {
        for direction in DIRECTIONS {
            let base = timed(motion(preset), direction);
            for speed in [0.5, 0.75, 1.5, 2.0] {
                let settings = MotionSettings {
                    speed,
                    close_speed: speed,
                    ..motion(preset)
                };
                let scaled = timed(settings, direction);
                let ms = |value: f64| round_half_up(value / speed);
                for (scaled, base) in tracks(&scaled).into_iter().zip(tracks(&base)) {
                    assert_eq!(scaled.curve, base.curve);
                    assert_eq!((scaled.ms, scaled.delay), (ms(base.ms), ms(base.delay)));
                }
                assert_eq!(scaled.enter_ms, ms(base.enter_ms));
                assert_eq!(scaled.enter_delay, ms(base.enter_delay));
                assert_eq!(scaled.leave_ms, ms(base.leave_ms));
                assert_eq!(scaled.bloom_ms, ms(base.bloom_ms));
                assert!(scaled.height.ms + scaled.height.delay <= (600.0 / speed).ceil());
            }
        }
    }
}

#[test]
fn reduced_motion_ignores_the_speed() {
    for preset in Preset::ALL {
        for direction in DIRECTIONS {
            for speed in [0.5, 0.75, 1.5, 2.0] {
                let settings = MotionSettings {
                    speed,
                    reduced: true,
                    ..motion(preset)
                };
                assert_eq!(timed(settings, direction), reduced(preset, direction));
            }
        }
    }
}

#[test]
fn closing_starts_slower_than_opening_and_both_stay_in_range() {
    assert_eq!(MotionSettings::default().speed, 1.5);
    assert_eq!(clamp_speed(0.5), 0.5);
    assert_eq!(clamp_speed(1.5), 1.5);
    assert_eq!(MotionSettings::default().close_speed, 1.0);
    assert_eq!(clamp_speed(0.2), 0.25);
    assert_eq!(clamp_speed(4.0), 3.0);
    assert_eq!(clamp_speed(f64::NAN), 1.0);
}

#[test]
fn a_slide_takes_the_time_it_is_given_and_reduced_motion_caps_it() {
    let settings = motion(Preset::Unified);
    let slide = settings.slide(320.0, &CALM);
    assert_eq!(tracks(&slide).map(|track| track.ms), [320.0; 3]);
    assert!(slide.enter_delay + slide.enter_ms <= slide.height.ms);
    let calm = MotionSettings {
        reduced: true,
        ..settings
    };
    assert_eq!(calm.slide(320.0, &CALM).height.ms, CALM.close_ms);
    let quick = MotionSettings {
        speed: 2.0,
        ..settings
    };
    assert_eq!(quick.slide(320.0, &CALM).height.ms, 160.0);
}
