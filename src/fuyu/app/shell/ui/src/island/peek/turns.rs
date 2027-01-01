use app_shell_core::{bar::peek, open::session::OpenedBy};
use gpui::{Context, ScrollEvent, Window};

use super::{Face, Island, now};

const WHEEL_STEP: f64 = 4.0;

impl Island {
    pub(crate) fn select_peek(&mut self, turn: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.picture.is_some() || self.wanted_face() != Face::Peek {
            return;
        }
        if self.peek.pages.is_paged() {
            return self.turn_glance(turn, window, cx);
        }
        let at = now(cx);
        let chosen = self.choose_peeks(at, app_kit::Lang::En);
        let together = self.cards_together();
        let turns = chosen.ordered.len().div_ceil(together).max(1);
        let turn = turn % turns;
        let urgent = chosen.ordered.first().is_some_and(|card| card.urgent);
        self.peek.hovered_item = None;
        let offset = turn as f64 * peek::ROTATE_MS;
        self.peek.rotate_from = at - offset;
        if self.peek.card_hovered {
            self.peek.paused_elapsed = Some(offset);
        }
        self.peek.manual_turn = (!self.settings.peek.rotates || urgent).then_some(turn);
        self.changed(window, cx);
    }

    pub(in crate::island) fn step_peek(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) {
        let at = now(cx);
        let chosen = self.choose_peeks(at, app_kit::Lang::En);
        let together = self.cards_together();
        let turns = chosen.ordered.len().div_ceil(together);
        if turns <= 1 {
            return;
        }
        let current = chosen
            .dots
            .iter()
            .find(|dot| dot.active)
            .map_or(0, |dot| dot.turn);
        let next = if forward {
            (current + 1) % turns
        } else {
            (current + turns - 1) % turns
        };
        self.select_peek(next, window, cx);
    }

    pub(in crate::island) fn peek_scrolled(
        &mut self,
        event: &ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.face != Face::Peek {
            return false;
        }
        if self.peek.pages.is_paged() {
            return self.glance_scrolled(event, window, cx);
        }
        let moved = event.delta.pixel_delta(window.line_height());
        let down = -f64::from(f32::from(moved.y));
        let mut sideways = -f64::from(f32::from(moved.x));
        if event.modifiers.shift && sideways.abs() <= f64::EPSILON {
            sideways = down;
        }
        if sideways.abs() > down.abs() && sideways.abs() >= WHEEL_STEP {
            self.step_peek(sideways > 0.0, window, cx);
            true
        } else if down >= WHEEL_STEP {
            self.close_peek(true);
            self.unfold(OpenedBy::Click, window, cx);
            true
        } else if down <= -WHEEL_STEP {
            self.dismiss_peek(window, cx);
            true
        } else {
            false
        }
    }
}
