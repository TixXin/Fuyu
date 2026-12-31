use super::{
    curve::{EASE, STANDARD},
    preset::{Direction, Timing, Track},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub width: f64,
    pub height: f64,
    pub radii: [f64; 4],
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub shape: Shape,
    pub collapsed: f64,
    pub expanded: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Leg<const N: usize> {
    from: [f64; N],
    to: [f64; N],
    tracks: [Track; N],
    since: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Morph {
    shell: Leg<6>,
    layers: Leg<2>,
}

fn between(from: f64, to: f64, progress: f64) -> f64 {
    from + (to - from) * progress
}

fn progress(elapsed: f64, track: Track) -> f64 {
    let time = elapsed - track.delay;
    if time < 0.0 {
        0.0
    } else if track.ms <= 0.0 {
        1.0
    } else {
        track.curve.at(time / track.ms)
    }
}

impl Shape {
    fn sides(self) -> [f64; 6] {
        let [top_left, top_right, bottom_right, bottom_left] = self.radii;
        [self.width, self.height, top_left, top_right, bottom_right, bottom_left]
    }
}

impl Frame {
    pub fn collapsed(shape: Shape) -> Self {
        Self {
            shape,
            collapsed: 1.0,
            expanded: 0.0,
        }
    }

    pub fn bare(shape: Shape) -> Self {
        Self {
            shape,
            collapsed: 0.0,
            expanded: 0.0,
        }
    }

    pub fn peek(shape: Shape) -> Self {
        Self {
            shape,
            collapsed: 1.0,
            expanded: 1.0,
        }
    }

    pub fn expanded(shape: Shape) -> Self {
        Self {
            shape,
            collapsed: 0.0,
            expanded: 1.0,
        }
    }
}

impl<const N: usize> Leg<N> {
    fn still(at: [f64; N]) -> Self {
        let track = Track {
            ms: 0.0,
            delay: 0.0,
            curve: EASE,
        };
        Self {
            from: at,
            to: at,
            tracks: [track; N],
            since: 0.0,
        }
    }

    fn turn(&mut self, to: [f64; N], tracks: [Track; N], now: f64) {
        if to != self.to {
            *self = Self {
                from: self.at(now),
                to,
                tracks,
                since: now,
            };
        }
    }

    fn done(&self, now: f64) -> bool {
        let ended = |track: &Track| now - self.since >= track.ms + track.delay;
        self.tracks.iter().all(ended)
    }

    fn at(&self, now: f64) -> [f64; N] {
        let elapsed = (now - self.since).max(0.0);
        std::array::from_fn(|at| {
            let share = progress(elapsed, self.tracks[at]);
            between(self.from[at], self.to[at], share)
        })
    }
}

fn layer_tracks(timing: Timing, direction: Direction) -> [Track; 2] {
    let enter = Track {
        ms: timing.enter_ms,
        delay: timing.enter_delay,
        curve: EASE,
    };
    let leave = |curve| Track {
        ms: timing.leave_ms,
        delay: 0.0,
        curve,
    };
    match direction {
        Direction::Open => [leave(EASE), enter],
        Direction::Close => [enter, leave(STANDARD)],
    }
}

impl Morph {
    pub fn still(frame: Frame) -> Self {
        Self {
            shell: Leg::still(frame.shape.sides()),
            layers: Leg::still([frame.collapsed, frame.expanded]),
        }
    }

    pub fn turn(&mut self, to: Frame, timing: Timing, direction: Direction, now: f64) {
        let shell = [timing.width, timing.height, timing.radius, timing.radius, timing.radius, timing.radius];
        self.shell.turn(to.shape.sides(), shell, now);
        let layers = layer_tracks(timing, direction);
        self.layers.turn([to.collapsed, to.expanded], layers, now);
    }

    pub fn swap_expanded(&mut self, timing: Timing, now: f64) {
        self.layers = Leg {
            from: [self.layers.at(now)[0], 0.0],
            to: [0.0, 1.0],
            tracks: layer_tracks(timing, Direction::Open),
            since: now,
        };
    }

    pub fn done(&self, now: f64) -> bool {
        self.shell.done(now) && self.layers.done(now)
    }

    pub fn at(&self, now: f64) -> Frame {
        let [width, height, top_left, top_right, bottom_right, bottom_left] = self.shell.at(now).map(|side| side.max(0.0));
        let [collapsed, expanded] = self.layers.at(now);
        Frame {
            shape: Shape {
                width,
                height,
                radii: [top_left, top_right, bottom_right, bottom_left],
            },
            collapsed,
            expanded,
        }
    }
}
