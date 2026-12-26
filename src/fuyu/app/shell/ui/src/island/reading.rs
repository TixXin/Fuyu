use std::time::Duration;

use app_shell_core::{
    arbiter::banner::{Banner, Button},
    open::reading::{Reading, View},
};
use gpui::{Bounds, Context, Pixels, Task, Window, point, px};

use super::{Island, now};
use crate::banner::CardScroll;

#[derive(Default)]
pub(super) struct Shown {
    of: Option<(String, String, u64)>,
    pub scroll: CardScroll,
    reading: Reading,
    page_step: f64,
    keys: Vec<String>,
    pub has_more: bool,
    pub asking: Option<Button>,
    asked_at: f64,
    forget: Option<Task<()>>,
    unlock: Option<(f64, Task<()>)>,
}

impl Shown {
    pub fn is_read(&self) -> bool {
        self.reading.is_done()
    }

    pub fn is_card(&self, banner: &Banner) -> bool {
        self.of.as_ref().is_some_and(|(plugin, id, revision)| {
            banner.is(plugin, id) && banner.revision == *revision
        })
    }

    fn view(&self) -> View {
        let size = |length: gpui::Pixels| f64::from(f32::from(length));
        let scroll = &self.scroll.handle;
        let height = size(scroll.bounds().size.height);
        View {
            top: -size(scroll.offset().y),
            height,
            whole: height + size(scroll.max_offset().y),
        }
    }
}

impl Island {
    fn visible_banner(&self) -> Option<&Banner> {
        self.desk.banners().shown().filter(|_| !self.is_hidden() && self.draws_a_card())
    }

    pub(super) fn measured_card(&self) -> Option<&Banner> {
        self.visible_banner().filter(|banner| {
            self.shown.is_card(banner) && self.shown.scroll.shown_at.is_some()
        })
    }

    pub fn page_card(&mut self, cx: &mut Context<Self>) -> bool {
        if self.measured_card().is_none() {
            return false;
        }
        let view = self.shown.view();
        let Some(next) = view.next_page() else { return false };
        let top = next.min(view.top + self.shown.page_step);
        if top <= view.top {
            return false;
        }
        let scroll = &self.shown.scroll.handle;
        scroll.set_offset(point(scroll.offset().x, px(-top as f32)));
        cx.notify();
        true
    }

    pub fn press_card_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(banner) = self.visible_banner() else { return false };
        let Some(button) = banner.buttons.iter().find(|button| button.shortcut == key) else {
            return false;
        };
        if button.disabled || button.busy || self.measured_card().is_none() {
            return true;
        }
        let button = button.clone();
        if button.after_reading && !self.shown.is_read() {
            self.page_card(cx);
            return true;
        }
        self.press_answer(&button, window, cx);
        true
    }

    pub(crate) fn press_answer(
        &mut self,
        button: &Button,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(banner) = self.measured_card() else { return };
        let at = now(cx);
        if button.disabled || button.busy || !self.shown.scroll.is_ready(button, at)
            || !banner.buttons.contains(button)
        {
            return;
        }
        if !button.confirm.is_empty() {
            let motion = app_kit::Theme::of(cx).motion;
            let patience = motion.confirm;
            let elapsed = at - self.shown.asked_at;
            if self.shown.asking.as_ref() != Some(button) || elapsed >= patience.as_secs_f64() * 1000.0 {
                let serial = self.shown.scroll.serial;
                self.shown.asking = Some(button.clone());
                self.shown.asked_at = at;
                self.shown.forget = Some(cx.spawn(async move |island, cx| {
                    cx.background_executor().timer(patience).await;
                    drop(island.update(cx, |island, cx| {
                        if island.shown.scroll.serial == serial && island.shown.asked_at == at
                            && island.shown.asking.take().is_some()
                        {
                            cx.notify();
                        }
                    }));
                }));
                cx.notify();
                return;
            }
            if elapsed < motion.press_gap.as_secs_f64() * 1000.0 {
                return;
            }
        }
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        self.answer(&plugin, &id, &button.action, window, cx);
    }

    pub(super) fn reset_card(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_read()
            && let Some((plugin, id, _)) = &self.shown.of
            && self.desk.banners().banner(plugin, id).is_some()
        {
            self.host.banner_read(plugin, id, false, cx);
        }
        let serial = self.shown.scroll.serial.wrapping_add(1);
        self.shown = Shown {
            of: self.desk.banners().shown().map(|banner| {
                (banner.plugin.clone(), banner.id.clone(), banner.revision)
            }),
            scroll: CardScroll { serial, ..CardScroll::default() },
            keys: std::mem::take(&mut self.shown.keys),
            ..Shown::default()
        };
    }

    fn sync_card(&mut self, cx: &mut Context<Self>) {
        let same = match self.desk.banners().shown() {
            Some(banner) => self.shown.is_card(banner),
            None => self.shown.of.is_none(),
        };
        if !same {
            self.reset_card(cx);
        }
    }

    pub(super) fn report_keys(&mut self, cx: &mut Context<Self>) {
        self.sync_card(cx);
        let shown = self.visible_banner();
        self.host.banner_seen(shown.map(|banner| (banner.plugin.as_str(), banner.id.as_str())), cx);
        let keys: Vec<String> = shown
            .into_iter()
            .flat_map(|banner| &banner.buttons)
            .filter(|button| !button.disabled && !button.busy && !button.shortcut.is_empty())
            .map(|button| button.shortcut.clone())
            .collect();
        if keys != self.shown.keys {
            self.host.card_keys(&keys, cx);
            self.shown.keys = keys;
        }
    }

    pub(super) fn turn_to_card(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.sync_card(cx);
        let Some(banner) = self.desk.banners().shown() else { return };
        if self.shown.asking.as_ref().is_some_and(|asked| !banner.buttons.contains(asked)) {
            self.shown.asking = None;
            self.shown.forget = None;
        }
        let at = now(cx);
        let next = banner.buttons.iter()
            .filter_map(|button| self.shown.scroll.ready_at(button))
            .filter(|until| *until > at)
            .min_by(f64::total_cmp);
        if self.shown.unlock.as_ref().map(|(until, _)| *until) != next {
            let serial = self.shown.scroll.serial;
            self.shown.unlock = next.map(|until| {
                let delay = Duration::from_millis((until - at).ceil() as u64);
                let wake = cx.spawn(async move |island, cx| {
                    cx.background_executor().timer(delay).await;
                    drop(island.update(cx, |island, cx| {
                        if island.shown.scroll.serial == serial {
                            island.shown.unlock = None;
                            cx.notify();
                        }
                    }));
                });
                (until, wake)
            });
        }
    }

    pub(crate) fn look_at_card(
        &mut self,
        serial: u64,
        height: f64,
        clip: Bounds<Pixels>,
        line: f64,
        scroll_buttons: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(banner) = self.visible_banner() else { return };
        if serial != self.shown.scroll.serial || !self.shown.is_card(banner) || height <= 0.0 {
            return;
        }
        let has_text = banner.has_view || !banner.body.is_empty();
        let scrollable = has_text || scroll_buttons;
        let needs_reading = has_text || banner.buttons.iter().any(|button| button.after_reading);
        let view = if scrollable {
            self.shown.view()
        } else {
            View { top: 0.0, height, whole: height }
        };
        let visible_height = if scrollable {
            let bounds = self.shown.scroll.handle.bounds();
            f64::from(f32::from(bounds.intersect(&clip).size.height)).max(0.0)
        } else {
            0.0
        };
        let visible = !scrollable || visible_height + 1.0 >= view.height;
        self.shown.page_step = visible_height - line.min(visible_height * 0.5);
        let first = self.shown.scroll.shown_at.is_none();
        let at = now(cx);
        self.shown.scroll.shown_at.get_or_insert(at);
        let has_more = view.height > 0.0 && view.next_page().is_some();
        let changed = std::mem::replace(&mut self.shown.has_more, has_more) != has_more;
        if needs_reading && visible && !self.shown.is_read() && !has_more
            && self.shown.reading.look(view)
        {
            self.shown.scroll.read_at = Some(at);
            if let Some((plugin, id, _)) = &self.shown.of {
                self.host.banner_read(plugin, id, true, cx);
            }
            cx.notify();
        } else if first || changed {
            cx.notify();
        }
    }
}
