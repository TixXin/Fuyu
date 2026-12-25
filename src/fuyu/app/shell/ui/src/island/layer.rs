use std::time::Duration;

use app_kit::toast::Toast;
use app_shell_core::open::session::OpenedBy;
use gpui::{Context, Task, Window};

use super::{Island, now};
use crate::words::goes_behind;

const DROPS_AFTER: Duration = Duration::from_millis(1200);
const SAID_FOR: Duration = Duration::from_millis(1400);
const ONE_PRESS_MS: f64 = 200.0;
const SAYS: &str = "behind";

#[derive(Default)]
pub(super) struct Layer {
    behind: bool,
    dropped: bool,
    drops: Option<Task<()>>,
    pressed_at: Option<f64>,
}

impl Island {
    pub fn is_behind(&self) -> bool {
        self.layer.behind
    }

    #[cfg(test)]
    pub fn is_below(&self) -> bool {
        self.layer.dropped
    }

    pub fn go_behind(&mut self, keys: &str, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.layer.behind, true) {
            return;
        }
        let words = goes_behind(keys, Self::theme(cx).lang);
        self.say(Toast::new(SAYS, words).stay(SAID_FOR), window, cx);
        self.layer.drops = Some(cx.spawn(async move |island, cx| {
            cx.background_executor().timer(DROPS_AFTER).await;
            drop(island.update(cx, |island, _| island.drop_behind()));
        }));
    }

    pub fn come_front(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.layer.behind) {
            return;
        }
        self.layer.drops = None;
        if std::mem::take(&mut self.layer.dropped) {
            self.put_on_top(true);
        }
        if self.is_saying(SAYS) {
            self.unsay(window, cx);
        }
    }

    fn drop_behind(&mut self) {
        self.layer.dropped = true;
        self.put_on_top(false);
    }

    fn put_on_top(&self, on: bool) {
        let Some(seat) = self.seat() else { return };
        seat.panel.soon(move |panel| {
            if !panel.topmost(on) {
                log::warn!("the island could not change its layer, wanted in front: {on}");
            }
        });
    }

    pub fn open_key_pressed(
        &mut self,
        was_away: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = now(cx);
        let again = self.layer.pressed_at;
        if again.is_some_and(|before| (0.0..ONE_PRESS_MS).contains(&(at - before))) {
            return;
        }
        self.layer.pressed_at = Some(at);
        if self.is_open() && !was_away {
            self.fold(window, cx);
        } else {
            self.unfold(OpenedBy::Shortcut, window, cx);
        }
    }
}
