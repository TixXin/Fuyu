use std::time::Instant;

use gpui::{App, Window};

use crate::theme::{Motion, slide, travel};

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    since: Option<Instant>,
    far: bool,
}

impl Tween {
    pub const fn new(value: f32) -> Self {
        Self { from: value, to: value, since: None, far: false }
    }

    fn part(&self, now: Instant) -> f32 {
        if self.from == self.to {
            return 1.0;
        }
        let Some(since) = self.since else { return 1.0 };
        let length = if self.far { Motion::STANDARD.travel } else { Motion::STANDARD.slide };
        let gone = now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32();
        gone.clamp(0.0, 1.0)
    }

    fn value(&self, now: Instant) -> f32 {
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
        let now = cx.background_executor().now();
        let from = if cx.reduce_motion() { to } else { self.value(now) };
        *self = Self { from, to, since: Some(now), far };
    }

    pub fn now(&self, window: &Window, cx: &App) -> f32 {
        let now = cx.background_executor().now();
        if self.part(now) < 1.0 {
            window.request_animation_frame();
        }
        self.value(now)
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    #[gpui::test]
    fn a_tween_finishes_on_monotonic_time_without_relying_on_wall_clock(cx: &mut TestAppContext) {
        let mut tween = Tween::new(0.0);
        cx.update(|cx| tween.aim(1.0, cx));
        let start = cx.update(|cx| cx.background_executor().now());
        assert!(tween.part(start) < 1.0);
        let later = start + Motion::STANDARD.slide;
        assert_eq!(tween.part(later), 1.0);
        assert_eq!(tween.value(later), 1.0);
        cx.executor().advance_clock(Motion::STANDARD.slide);
        let done = cx.update(|cx| cx.background_executor().now());
        assert_eq!(tween.part(done), 1.0);
        assert_eq!(tween.value(done), 1.0);
        if let Some(jumped_back) = start.checked_sub(std::time::Duration::from_secs(60).min(Motion::STANDARD.slide)) {
            assert_eq!(tween.part(jumped_back), 0.0);
        }
    }
}
