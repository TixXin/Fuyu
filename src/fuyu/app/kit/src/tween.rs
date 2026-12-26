use std::time::Duration;

use gpui::{App, Window};

use crate::{control::clock, theme::{Motion, slide}};

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    since: Duration,
}

impl Tween {
    pub const fn new(value: f32) -> Self {
        Self { from: value, to: value, since: Duration::ZERO }
    }

    fn part(&self, now: Duration) -> f32 {
        let gone = now.saturating_sub(self.since).as_secs_f32() / Motion::STANDARD.slide.as_secs_f32();
        if self.from == self.to { 1.0 } else { gone.clamp(0.0, 1.0) }
    }

    fn value(&self, now: Duration) -> f32 {
        self.from + (self.to - self.from) * slide(self.part(now))
    }

    pub fn aim(&mut self, to: f32, cx: &App) {
        if self.to == to {
            return;
        }
        let now = clock(cx);
        let from = if cx.reduce_motion() { to } else { self.value(now) };
        *self = Self { from, to, since: now };
    }

    pub fn now(&self, window: &Window, cx: &App) -> f32 {
        let now = clock(cx);
        if self.part(now) < 1.0 {
            window.request_animation_frame();
        }
        self.value(now)
    }
}
