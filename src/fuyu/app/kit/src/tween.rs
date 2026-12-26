use std::time::Duration;

use gpui::{App, Window};

use crate::{control::clock, theme::{Motion, slide, travel}};

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    since: Duration,
    far: bool,
}

impl Tween {
    pub const fn new(value: f32) -> Self {
        Self { from: value, to: value, since: Duration::ZERO, far: false }
    }

    fn part(&self, now: Duration) -> f32 {
        let length = if self.far { Motion::STANDARD.travel } else { Motion::STANDARD.slide };
        let gone = now.saturating_sub(self.since).as_secs_f32() / length.as_secs_f32();
        if self.from == self.to { 1.0 } else { gone.clamp(0.0, 1.0) }
    }

    fn value(&self, now: Duration) -> f32 {
        let part = self.part(now);
        self.from + (self.to - self.from) * if self.far { travel(part) } else { slide(part) }
    }

    pub const fn target(&self) -> f32 {
        self.to
    }

    pub fn aim(&mut self, to: f32, cx: &App) {
        self.turn(to, false, cx);
    }

    pub fn travel(&mut self, to: f32, cx: &App) {
        self.turn(to, true, cx);
    }

    fn turn(&mut self, to: f32, far: bool, cx: &App) {
        if self.to == to {
            return;
        }
        let now = clock(cx);
        let from = if cx.reduce_motion() { to } else { self.value(now) };
        *self = Self { from, to, since: now, far };
    }

    pub fn now(&self, window: &Window, cx: &App) -> f32 {
        let now = clock(cx);
        if self.part(now) < 1.0 {
            window.request_animation_frame();
        }
        self.value(now)
    }
}
