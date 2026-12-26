use app_kit::toast::Toast;
use app_shell_core::open::session::OpenedBy;
use gpui::{Context, Task, Window};

use super::{Island, now};
use crate::words::goes_behind;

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
        let theme = Self::theme(cx);
        let (motion, words) = (theme.motion, goes_behind(keys, theme.lang));
        self.say(Toast::new(SAYS, words).stay(motion.farewell), window, cx);
        self.layer.drops = Some(cx.spawn(async move |island, cx| {
            cx.background_executor().timer(motion.sink).await;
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
        let same = Self::theme(cx).motion.same_press.as_secs_f64() * 1000.0;
        let again = self.layer.pressed_at;
        if again.is_some_and(|before| (0.0..same).contains(&(at - before))) {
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
