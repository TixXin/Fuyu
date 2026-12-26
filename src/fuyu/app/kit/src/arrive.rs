use gpui::{App, Styled, Window};

use crate::{theme::unit, tween::Tween};

const AWAY: f32 = 14.0;

#[derive(Clone, Copy, Debug)]
pub struct Arrive {
    came: Tween,
    from: f32,
}

impl Default for Arrive {
    fn default() -> Self {
        Self { came: Tween::new(1.0), from: 0.0 }
    }
}

impl Arrive {
    pub fn start(&mut self, from: f32, cx: &App) {
        let mut came = Tween::new(0.0);
        came.aim(1.0, cx);
        *self = Self { came, from };
    }

    pub fn dress<E: Styled>(self, window: &Window, cx: &App) -> impl Fn(E) -> E + use<E> {
        let came = self.came.now(window, cx);
        let along = self.from * AWAY * (1.0 - came);
        move |made| made.relative().left(unit(along)).opacity(came)
    }
}
