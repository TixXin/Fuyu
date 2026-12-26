use std::time::Duration;

use super::state::Stage;

pub fn slide_progress(elapsed: Duration, whole: Duration) -> f64 {
    if elapsed >= whole {
        1.0
    } else {
        elapsed.as_secs_f64() / whole.as_secs_f64()
    }
}

pub fn slide_position(start: (i32, i32), target: (i32, i32), progress: f64) -> (i32, i32) {
    let eased = 1.0 - (1.0 - progress.clamp(0.0, 1.0)).powi(3);
    let between = |from: i32, to: i32| {
        let (from, to) = (f64::from(from), f64::from(to));
        (from + (to - from) * eased).round() as i32
    };
    (between(start.0, target.0), between(start.1, target.1))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slide {
    pub generation: u64,
    pub target: (i32, i32),
}

pub fn continues_slide(
    running: Option<Slide>,
    generation: u64,
    target: (i32, i32),
    animate: bool,
) -> bool {
    !animate && running == Some(Slide { generation, target })
}

pub fn should_slide(previous: &Stage, next: &Stage) -> bool {
    previous.tucked != next.tucked
        || previous.out_at_top != next.out_at_top
        || (next.tucked
            && (previous.tuck_style != next.tuck_style
                || previous.tuck_lip_height != next.tuck_lip_height))
}
