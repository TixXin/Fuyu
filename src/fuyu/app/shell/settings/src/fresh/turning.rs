use app_kit::Arrive;
use gpui::{Context, SharedString, Window};

use super::{FreshSettings, pages, try_update::TryUpdate};

const FAR: f32 = 1.5;

const ORDER: [&str; 8] = [crate::pages::LOOK, pages::BEHAVIOR, pages::MOTION, pages::HOME, pages::BAR, pages::PLACE, pages::TEXT, pages::DEMO];

fn spot(page: &str) -> (usize, bool) {
    let tab = if pages::is_size(page) { pages::BAR } else { pages::tab_of(page) };
    (ORDER.iter().position(|one| *one == tab).unwrap_or_default(), pages::is_deep(page))
}

fn way(from: &str, to: &str) -> f32 {
    if !(pages::is_tab(from) && pages::is_tab(to)) {
        return 0.0;
    }
    match spot(to).cmp(&spot(from)) {
        std::cmp::Ordering::Less => -FAR,
        std::cmp::Ordering::Equal => 0.0,
        std::cmp::Ordering::Greater => FAR,
    }
}

impl FreshSettings {
    pub(super) fn turned(&mut self, to: &str, cx: &Context<Self>) {
        self.turning = None;
        self.turn_wait = None;
        if self.quiet_preview(cx) {
            self.turn = Arrive::default();
            return;
        }
        match way(&self.at, to) {
            0.0 => self.turn = Arrive::default(),
            toward => self.turn.start(toward, cx),
        }
    }

    pub(super) fn slide_to(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if to == self.at {
            if self.turning.take().is_some() {
                self.turn_wait = None;
                self.turn.turn_back(cx);
                cx.notify();
            }
            return;
        }
        let toward = way(&self.at, &to);
        if toward == 0.0 || self.quiet_preview(cx) {
            return self.enter(to, window, cx);
        }
        if let Some(previous) = self.turning.replace(to) {
            if way(&self.at, &previous) == toward {
                cx.notify();
                return;
            }
            self.turn_wait = None;
        }
        self.stop_replay();
        self.end_act(window, cx);
        let wait = self.turn.leave(toward, cx);
        self.turn_wait = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            this.try_update_in(cx, |this, window, cx| {
                if let Some(to) = this.turning.take() {
                    this.go(to, window, cx);
                }
            });
        }));
        cx.notify();
    }
}
