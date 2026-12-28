use app_kit::Arrive;
use gpui::{Context, SharedString, Window};

use super::{FreshSettings, pages};

const FAR: f32 = 2.5;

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
        match way(&self.at, to) {
            0.0 => self.turn = Arrive::default(),
            toward => self.turn.start(toward, cx),
        }
    }

    pub(super) fn slide_to(&mut self, to: SharedString, window: &mut Window, cx: &mut Context<Self>) {
        if to == self.at {
            if self.turning.take().is_some() {
                self.turn.start(0.0, cx);
                cx.notify();
            }
            return;
        }
        let toward = way(&self.at, &to);
        if toward == 0.0 {
            return self.enter(to, window, cx);
        }
        if self.turning.replace(to).is_some() {
            cx.notify();
            return;
        }
        let wait = self.turn.leave(toward, cx);
        cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(to) = this.turning.take() {
                    this.go(to, window, cx);
                }
            });
        }).detach();
        cx.notify();
    }
}
