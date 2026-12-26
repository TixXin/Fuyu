use app_shell_core::{
    arbiter::banner::Button,
    open::reading::{Reading, View},
};
use gpui::{Context, ScrollHandle, Window, point, px};

use super::{Island, now};

#[derive(Default)]
pub(super) struct Shown {
    of: Option<(String, String)>,
    pub scroll: ScrollHandle,
    reading: Reading,
    since: Vec<(String, f64)>,
    read_at: Option<f64>,
    keys: Vec<String>,
    pub has_more: bool,
    pub asking: Option<Button>,
    asked_at: f64,
    forget: Option<gpui::Task<()>>,
}

impl Shown {
    pub fn is_read(&self) -> bool {
        self.reading.is_done()
    }

    pub fn is_card(&self, plugin: &str, id: &str) -> bool {
        let of = self.of.as_ref();
        of.is_some_and(|(of, card)| of == plugin && card == id)
    }

    fn is_ready(&self, button: &Button, at: f64) -> bool {
        let known = self
            .since
            .iter()
            .find(|(action, _)| *action == button.action);
        let since = known.map_or(f64::INFINITY, |(_, since)| *since);
        let from = if button.after_reading {
            since.max(self.read_at.unwrap_or(f64::INFINITY))
        } else {
            since
        };
        at >= from + f64::from(button.delay_ms)
    }

    fn offer(&mut self, buttons: &[Button], at: f64) {
        let since = |action: &String| {
            let known = self.since.iter().find(|(known, _)| known == action);
            known.map_or(at, |(_, since)| *since)
        };
        let offered: Vec<_> = buttons
            .iter()
            .map(|button| (button.action.clone(), since(&button.action)))
            .collect();
        let is_new = |button: &Button| {
            button.after_reading && !self.since.iter().any(|(known, _)| *known == button.action)
        };
        if buttons.iter().any(is_new) {
            self.reading.again();
        }
        if self.asking.as_ref().is_some_and(|asked| !buttons.contains(asked)) {
            self.asking = None;
            self.forget = None;
        }
        self.since = offered;
    }

    fn view(&self) -> View {
        let size = |length: gpui::Pixels| f64::from(f32::from(length));
        let height = size(self.scroll.bounds().size.height);
        View {
            top: -size(self.scroll.offset().y),
            height,
            whole: height + size(self.scroll.max_offset().y),
        }
    }
}

impl Island {
    pub fn page_card(&mut self, cx: &mut Context<Self>) -> bool {
        if self.shown.reading.is_done() || self.shown.of.is_none() {
            return false;
        }
        if let Some(top) = self.shown.view().next_page() {
            let left = self.shown.scroll.offset().x;
            self.shown.scroll.set_offset(point(left, px(-top as f32)));
            cx.notify();
        }
        true
    }

    pub fn press_card_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let pressed = self.shown_buttons().find_map(|(plugin, id, button)| {
            let same = button.shortcut == key;
            same.then(|| (plugin.to_owned(), id.to_owned(), button.clone()))
        });
        let Some((plugin, id, button)) = pressed else {
            return false;
        };
        if button.disabled || button.busy {
            return true;
        }
        if button.after_reading && self.page_card(cx) {
            return true;
        }
        self.press_answer(&plugin, &id, &button, window, cx);
        true
    }

    pub(crate) fn press_answer(
        &mut self,
        plugin: &str,
        id: &str,
        button: &Button,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let at = now(cx);
        if button.disabled || button.busy || !self.shown.is_ready(button, at)
            || !self.shown_buttons().any(|(owner, card, one)| owner == plugin && card == id && one == button)
        {
            return;
        }
        if !button.confirm.is_empty() {
            let motion = app_kit::Theme::of(cx).motion;
            let patience = motion.confirm;
            let elapsed = at - self.shown.asked_at;
            if self.shown.asking.as_ref() != Some(button) || elapsed >= patience.as_secs_f64() * 1000.0 {
                self.shown.asking = Some(button.clone());
                self.shown.asked_at = at;
                self.shown.forget = Some(cx.spawn(async move |island, cx| {
                    cx.background_executor().timer(patience).await;
                    drop(island.update(cx, |island, cx| {
                        island.shown.asking = None;
                        cx.notify();
                    }));
                }));
                cx.notify();
                return;
            }
            if elapsed < motion.press_gap.as_secs_f64() * 1000.0 {
                return;
            }
        }
        self.answer(plugin, id, &button.action, window, cx);
    }

    fn shown_buttons(&self) -> impl Iterator<Item = (&str, &str, &Button)> {
        let visible = !self.is_hidden() && (self.is_open() || self.shows_card());
        let shown = self.desk.banners().shown().filter(|_| visible);
        shown.into_iter().flat_map(|banner| {
            let (plugin, id) = (banner.plugin.as_str(), banner.id.as_str());
            banner
                .buttons
                .iter()
                .map(move |button| (plugin, id, button))
        })
    }

    pub(super) fn report_keys(&mut self, cx: &mut Context<Self>) {
        let shown = self.desk.banners().shown().filter(|_| !self.is_hidden() && self.draws_a_card());
        self.host.banner_seen(shown.map(|banner| (banner.plugin.as_str(), banner.id.as_str())), cx);
        let keys: Vec<String> = self
            .shown_buttons()
            .filter(|(_, _, button)| !button.disabled && !button.busy && !button.shortcut.is_empty())
            .map(|(_, _, button)| button.shortcut.clone())
            .collect();
        if keys != self.shown.keys {
            self.host.card_keys(&keys, cx);
            self.shown.keys = keys;
        }
    }

    pub(super) fn turn_to_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.desk.banners().shown();
        let of = shown.map(|banner| (banner.plugin.clone(), banner.id.clone()));
        if of != self.shown.of {
            self.shown = Shown {
                of,
                keys: std::mem::take(&mut self.shown.keys),
                ..Shown::default()
            };
        }
        if let Some(banner) = self.desk.banners().shown() {
            self.shown.offer(&banner.buttons, now(cx));
            cx.defer_in(window, |island, _, cx| island.look_at_card(cx));
        }
    }

    fn look_at_card(&mut self, cx: &mut Context<Self>) {
        let view = self.shown.view();
        let has_more = view.next_page().is_some();
        if std::mem::replace(&mut self.shown.has_more, has_more) != has_more {
            cx.notify();
        }
        if !self.shown.reading.look(view) {
            return;
        }
        let done = self.shown.is_read();
        self.shown.read_at = done.then(|| now(cx));
        if let Some((plugin, id)) = &self.shown.of {
            self.host.banner_read(plugin, id, done, cx);
        }
        cx.notify();
    }
}
