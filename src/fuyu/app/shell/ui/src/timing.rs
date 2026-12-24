use std::time::Duration;

use app_kit::{
    Motion,
    openings::{Calm, Opening, Openings, Span},
};
use app_shell_core::motion::{
    lengths::{self, Length, Lengths},
    preset::{Direction, MotionSettings, Preset, Timing},
};

fn ms(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

fn length(span: Span) -> Length {
    Length {
        ms: ms(span.time),
        delay: ms(span.delay),
    }
}

fn lengths(opening: &Opening) -> Lengths {
    Lengths {
        width: length(opening.width),
        height: length(opening.height),
        radius: length(opening.radius),
        enter: length(opening.enter),
        leave_ms: ms(opening.leave),
        bloom_ms: ms(opening.bloom),
        rebound_ms: ms(opening.rebound),
    }
}

fn calm(calm: &Calm) -> lengths::Calm {
    lengths::Calm {
        open_ms: ms(calm.open),
        close_ms: ms(calm.close),
        enter_ms: ms(calm.enter),
        leave_ms: ms(calm.leave),
    }
}

fn opening(openings: &Openings, preset: Preset, direction: Direction) -> &Opening {
    let pair = match preset {
        Preset::Unified => &openings.unified,
        Preset::Pop => &openings.pop,
        Preset::Lively => &openings.lively,
        Preset::Spring => &openings.spring,
        Preset::Snappy => &openings.snappy,
        Preset::Soft => &openings.soft,
        Preset::Unfold => &openings.unfold,
        Preset::Smooth => &openings.smooth,
        Preset::Fast => &openings.fast,
        Preset::Bouncy => &openings.bouncy,
        Preset::Still => &openings.still,
    };
    match direction {
        Direction::Open => &pair.open,
        Direction::Close => &pair.close,
    }
}

pub fn turn(settings: &MotionSettings, motion: &Motion, direction: Direction) -> Timing {
    let opening = opening(&motion.openings, settings.preset, direction);
    settings.timing(direction, &lengths(opening), &calm(&motion.openings.calm))
}

pub fn slide(settings: &MotionSettings, motion: &Motion) -> Timing {
    let openings = &motion.openings;
    settings.slide(ms(openings.slide), &calm(&openings.calm))
}
