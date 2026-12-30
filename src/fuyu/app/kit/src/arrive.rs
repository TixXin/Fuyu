use std::time::Duration;

use gpui::{App, Styled, Window};

use crate::{theme::{Motion, unit}, tween::Tween};

const AWAY: f32 = 12.0;

#[derive(Clone, Copy, Debug)]
pub struct Arrive {
    shown: Tween,
    away: Tween,
}

impl Default for Arrive {
    fn default() -> Self {
        Self { shown: Tween::new(1.0), away: Tween::new(0.0) }
    }
}

impl Arrive {
    pub fn start(&mut self, from: f32, cx: &App) {
        let seen = if self.shown.rests(cx) { 0.0 } else { self.shown.seen(cx) };
        *self = Self { shown: Tween::new(seen), away: Tween::new(from) };
        self.shown.aim(1.0, cx);
        self.away.aim(0.0, cx);
    }

    pub fn leave(&mut self, toward: f32, cx: &App) -> Duration {
        self.shown.aim_in(0.0, cx);
        self.away.aim_in(-toward, cx);
        if cx.reduce_motion() { Duration::ZERO } else { Motion::STANDARD.fast }
    }

    pub fn turn_back(&mut self, cx: &App) {
        self.shown.aim_in(1.0, cx);
        self.away.aim_in(0.0, cx);
    }

    pub fn dress<E: Styled>(self, window: &Window, cx: &App) -> impl Fn(E) -> E + use<E> {
        let (shown, away) = (self.shown.now(window, cx), self.away.now(window, cx));
        let along = window.pixel_snap(unit(away * AWAY).to_pixels(window.rem_size()));
        move |made| made.relative().left(along).opacity(shown)
    }
}

#[cfg(test)]
mod tests {
    use gpui::TestAppContext;

    use super::*;

    fn seen(arrive: &Arrive, cx: &mut TestAppContext) -> (f32, f32) {
        cx.update(|cx| (arrive.shown.seen(cx), arrive.away.seen(cx)))
    }

    #[gpui::test]
    fn turning_back_goes_on_from_what_is_seen(cx: &mut TestAppContext) {
        let mut arrive = Arrive::default();
        assert_eq!(cx.update(|cx| arrive.leave(1.0, cx)), Motion::STANDARD.fast);
        cx.executor().advance_clock(Motion::STANDARD.fast / 4);
        let left = seen(&arrive, cx);
        assert!(left.0 > 0.0 && left.0 < 1.0 && left.1 < 0.0 && left.1 > -1.0, "{left:?}");
        cx.update(|cx| arrive.turn_back(cx));
        assert_eq!(seen(&arrive, cx), left);
        cx.executor().advance_clock(Motion::STANDARD.fast);
        assert_eq!(seen(&arrive, cx), (1.0, 0.0));
    }

    #[gpui::test]
    fn leaving_while_coming_goes_on_from_what_is_seen(cx: &mut TestAppContext) {
        let mut arrive = Arrive::default();
        cx.update(|cx| arrive.start(1.0, cx));
        assert_eq!(seen(&arrive, cx), (0.0, 1.0));
        cx.executor().advance_clock(Motion::STANDARD.slide / 8);
        let come = seen(&arrive, cx);
        cx.update(|cx| arrive.leave(-1.0, cx));
        assert_eq!(seen(&arrive, cx), come);
        cx.executor().advance_clock(Motion::STANDARD.fast);
        assert_eq!(seen(&arrive, cx), (0.0, 1.0));
    }

    #[gpui::test]
    fn less_motion_is_there_at_once(cx: &mut TestAppContext) {
        cx.update(|cx| cx.set_reduce_motion(true));
        let mut arrive = Arrive::default();
        cx.update(|cx| arrive.start(1.0, cx));
        assert_eq!(seen(&arrive, cx), (1.0, 0.0));
        assert_eq!(cx.update(|cx| arrive.leave(1.0, cx)), Duration::ZERO);
    }
}
