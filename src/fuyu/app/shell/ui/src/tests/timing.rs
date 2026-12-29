use app_kit::Motion;
use app_shell_core::motion::{
    bounce::Bounce,
    preset::{Direction, MotionSettings, Preset},
};

use crate::timing::{slide, turn};

const WINDOW_SHRINKS_AFTER_MS: f64 = 560.0;

#[test]
fn every_opening_of_the_theme_ends_before_the_window_shrinks() {
    for preset in Preset::ALL {
        for bounce in Bounce::ALL {
            for reduced in [false, true] {
                let settings = MotionSettings {
                    preset,
                    bounce,
                    reduced,
                    speed: 1.0,
                    ..MotionSettings::default()
                };
                for direction in [Direction::Open, Direction::Close] {
                    let timing = turn(&settings, &Motion::STANDARD, direction);
                    let end = timing.height.ms + timing.height.delay;
                    assert!(end <= WINDOW_SHRINKS_AFTER_MS, "{settings:?} {direction:?}");
                    if direction == Direction::Open {
                        let words = timing.enter_ms + timing.enter_delay;
                        assert!(words <= end, "{settings:?} words");
                    }
                }
                let timing = slide(&settings, &Motion::STANDARD);
                assert!(timing.height.ms <= WINDOW_SHRINKS_AFTER_MS);
            }
        }
    }
}
