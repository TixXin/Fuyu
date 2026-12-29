use std::time::Instant;

use gpui::{App, Window};

use crate::theme::{Motion, slide, travel};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Speed {
    Quick,
    Usual,
    Far,
}

#[derive(Clone, Copy, Debug)]
pub struct Tween {
    from: f32,
    to: f32,
    since: Option<Instant>,
    speed: Speed,
}

impl Tween {
    pub const fn new(value: f32) -> Self {
        Self { from: value, to: value, since: None, speed: Speed::Usual }
    }

    fn part(&self, now: Instant) -> f32 {
        if self.from == self.to {
            return 1.0;
        }
        let Some(since) = self.since else { return 1.0 };
        let length = match self.speed {
            Speed::Quick => Motion::STANDARD.fast,
            Speed::Usual => Motion::STANDARD.slide,
            Speed::Far => Motion::STANDARD.travel,
        };
        let gone = now.saturating_duration_since(since).as_secs_f32() / length.as_secs_f32();
        gone.clamp(0.0, 1.0)
    }

    fn value(&self, now: Instant) -> f32 {
        let part = self.part(now);
        if part >= 1.0 {
            return self.to;
        }
        self.from + (self.to - self.from) * if self.speed == Speed::Far { travel(part) } else { slide(part) }
    }

    pub const fn target(&self) -> f32 {
        self.to
    }

    pub fn aim(&mut self, to: f32, cx: &App) {
        self.turn(to, Speed::Usual, cx);
    }

    pub fn aim_in(&mut self, to: f32, cx: &App) {
        self.turn(to, Speed::Quick, cx);
    }

    pub fn travel(&mut self, to: f32, cx: &App) {
        self.turn(to, Speed::Far, cx);
    }

    fn turn(&mut self, to: f32, speed: Speed, cx: &App) {
        if self.to == to {
            return;
        }
        let now = cx.background_executor().now();
        let from = if cx.reduce_motion() { to } else { self.value(now) };
        *self = Self { from, to, since: Some(now), speed };
    }

    pub(crate) fn seen(&self, cx: &App) -> f32 {
        if cx.reduce_motion() { self.to } else { self.value(cx.background_executor().now()) }
    }

    pub(crate) fn rests(&self, cx: &App) -> bool {
        cx.reduce_motion() || self.part(cx.background_executor().now()) >= 1.0
    }

    pub fn now(&self, window: &Window, cx: &App) -> f32 {
        if !self.rests(cx) {
            window.request_animation_frame();
        }
        self.seen(cx)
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

    #[gpui::test]
    fn less_motion_ends_a_tween_that_is_already_on_its_way(cx: &mut TestAppContext) {
        let mut tween = Tween::new(0.0);
        cx.update(|cx| tween.aim(1.0, cx));
        assert!(cx.update(|cx| tween.seen(cx) < 1.0 && !tween.rests(cx)));
        cx.update(|cx| cx.set_reduce_motion(true));
        assert!(cx.update(|cx| tween.seen(cx) == 1.0 && tween.rests(cx)));
        cx.update(|cx| tween.travel(0.0, cx));
        assert!(cx.update(|cx| tween.seen(cx) == 0.0 && tween.rests(cx)));
    }

    #[gpui::test]
    fn a_quick_tween_is_there_after_the_fast_time(cx: &mut TestAppContext) {
        let mut tween = Tween::new(0.0);
        cx.update(|cx| tween.aim_in(1.0, cx));
        cx.executor().advance_clock(Motion::STANDARD.fast);
        assert!(cx.update(|cx| tween.seen(cx) == 1.0 && tween.rests(cx)));
    }
}
