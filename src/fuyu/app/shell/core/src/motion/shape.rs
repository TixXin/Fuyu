use super::{
    curve::EASE,
    preset::{Direction, Timing, Track},
};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Shape {
    pub width: f64,
    pub height: f64,
    pub radius: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub shape: Shape,
    pub collapsed: f64,
    pub expanded: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Morph {
    from: Frame,
    to: Frame,
    timing: Timing,
    direction: Direction,
    started_at: f64,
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

impl Frame {
    pub fn collapsed(shape: Shape) -> Self {
        Self {
            shape,
            collapsed: 1.0,
            expanded: 0.0,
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

impl Morph {
    pub fn still(frame: Frame) -> Self {
        let track = Track {
            ms: 0.0,
            delay: 0.0,
            curve: EASE,
        };
        Self {
            from: frame,
            to: frame,
            timing: Timing {
                width: track,
                height: track,
                radius: track,
                enter_ms: 0.0,
                enter_delay: 0.0,
                leave_ms: 0.0,
                bloom_ms: 0.0,
            },
            direction: Direction::Close,
            started_at: 0.0,
        }
    }

    pub fn target(&self) -> Frame {
        self.to
    }

    pub fn turn(&mut self, to: Frame, timing: Timing, direction: Direction, now: f64) {
        if to == self.to {
            return;
        }
        *self = Self {
            from: self.at(now),
            to,
            timing,
            direction,
            started_at: now,
        };
    }

    pub fn follow(&mut self, shape: Shape, now: f64) {
        if self.done(now) {
            self.from.shape = shape;
        }
        self.to.shape = shape;
    }

    pub fn done(&self, now: f64) -> bool {
        now - self.started_at >= self.timing.total_ms()
    }

    pub fn at(&self, now: f64) -> Frame {
        if self.done(now) {
            return self.to;
        }
        let elapsed = (now - self.started_at).max(0.0);
        let shape = |from, to, track| between(from, to, progress(elapsed, track)).max(0.0);
        let enter = Track {
            ms: self.timing.enter_ms,
            delay: self.timing.enter_delay,
            curve: EASE,
        };
        let leave = Track {
            ms: self.timing.leave_ms,
            delay: 0.0,
            curve: EASE,
        };
        let (collapsed, expanded) = match self.direction {
            Direction::Open => (leave, enter),
            Direction::Close => (enter, leave),
        };
        Frame {
            shape: Shape {
                width: shape(
                    self.from.shape.width,
                    self.to.shape.width,
                    self.timing.width,
                ),
                height: shape(
                    self.from.shape.height,
                    self.to.shape.height,
                    self.timing.height,
                ),
                radius: shape(
                    self.from.shape.radius,
                    self.to.shape.radius,
                    self.timing.radius,
                ),
            },
            collapsed: between(
                self.from.collapsed,
                self.to.collapsed,
                progress(elapsed, collapsed),
            ),
            expanded: between(
                self.from.expanded,
                self.to.expanded,
                progress(elapsed, expanded),
            ),
        }
    }
}
