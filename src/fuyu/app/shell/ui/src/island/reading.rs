use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use app_shell_core::{
    arbiter::banner::{Banner, Button},
    open::reading::{Reading, View},
};
use gpui::{Bounds, Context, Pixels, Task, Window, point, px};

use super::{Island, now};
use crate::{CardKeyTarget, banner::{AnswerSlot, CardScroll}};

#[cfg(test)]
mod tests;

#[derive(Default)]
struct Published {
    serial: Option<u64>,
    targets: Vec<(usize, CardKeyTarget)>,
    measured: bool,
}

#[derive(Default)]
pub(super) struct Shown {
    of: Option<Banner>,
    pub scroll: CardScroll,
    reading: Reading,
    page_step: f64,
    published: Published,
    shown_at: Option<Instant>,
    read_at: Option<Instant>,
    ignore_through: Option<Instant>,
    pub has_more: bool,
    pub asking: Option<Rc<AnswerSlot>>,
    asked_at: Option<Instant>,
    forget: Option<Task<()>>,
    unlock: Option<(f64, Task<()>)>,
}

impl Shown {
    pub fn is_read(&self) -> bool {
        self.reading.is_done()
    }

    pub fn is_card(&self, banner: &Banner) -> bool {
        self.of.as_ref().is_some_and(|shown| {
            banner.is(&shown.plugin, &shown.id) && banner.revision == shown.revision
        })
    }

    fn same_request(&self, banner: &Banner) -> bool {
        self.is_card(banner) && self.of.as_ref().is_some_and(|old| {
            banner.title == old.title && banner.body == old.body
                && banner.has_view == old.has_view && banner.sealed == old.sealed
                && banner.buttons == old.buttons
        })
    }

    fn same_question(&self, question: Option<&Rc<AnswerSlot>>) -> bool {
        match (self.asking.as_ref(), question) {
            (None, None) => true,
            (Some(current), Some(drawn)) => Rc::ptr_eq(current, drawn),
            _ => false,
        }
    }

    fn end_confirmation(&mut self, at: Instant) {
        if self.asking.is_none() && self.asked_at.take().is_some() {
            self.ignore_through = Some(at);
        }
    }

    fn accept_hit(&mut self, pressed_at: Instant, at: Instant, button: &Button) -> bool {
        self.end_confirmation(at);
        if !self.published.measured || pressed_at > at
            || self.ignore_through.is_some_and(|last| pressed_at <= last)
        {
            return false;
        }
        self.ignore_through = Some(pressed_at);
        if button.after_reading && !self.is_read() {
            return true;
        }
        let start = if button.after_reading { self.read_at } else { self.shown_at };
        start.is_some_and(|start| {
            pressed_at > start && pressed_at - start >= Duration::from_millis(button.delay_ms.into())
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
        if key.is_empty() || self.picture.is_some() {
            return false;
        }
        let mut matches = banner.buttons.iter().enumerate().filter(|(_, button)| button.shortcut == key);
        let Some((index, button)) = matches.next() else { return false };
        if matches.next().is_some() {
            return false;
        }
        let slot = AnswerSlot::new(banner, self.shown.scroll.serial, index, button);
        self.press_card_button(slot, None, window, cx);
        true
    }

    pub fn press_card_hit(
        &mut self,
        target: &CardKeyTarget,
        pressed_at: Instant,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.picture.is_some() {
            return false;
        }
        let published = &self.shown.published.targets;
        let Some(&(index, _)) = published.iter().find(|(_, key)| key == target) else {
            return false;
        };
        let Some(banner) = self.measured_card().filter(|banner| self.shown.same_request(banner)) else {
            return false;
        };
        let Some(button) = target.button(banner, self.shown.scroll.serial) else { return false };
        let slot = AnswerSlot::new(banner, self.shown.scroll.serial, index, button);
        self.press_card_button(slot, Some(pressed_at), window, cx)
    }

    fn press_card_button(
        &mut self,
        slot: AnswerSlot,
        pressed_at: Option<Instant>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let button = &slot.button;
        if button.disabled || button.busy {
            return false;
        }
        if let Some(pressed) = pressed_at
            && !self.shown.accept_hit(pressed, cx.background_executor().now(), button)
        {
            return false;
        }
        if button.after_reading && !self.shown.is_read() {
            return self.page_card(cx);
        }
        self.try_answer(&slot, pressed_at, window, cx)
    }

    pub(crate) fn press_answer(
        &mut self,
        slot: &AnswerSlot,
        question: Option<&Rc<AnswerSlot>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shown.same_question(question) {
            self.try_answer(slot, None, window, cx);
        }
    }

    fn try_answer(
        &mut self,
        slot: &AnswerSlot,
        pressed_at: Option<Instant>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(banner) = self.measured_card() else { return false };
        let button = &slot.button;
        if self.picture.is_some() || !self.shown.published.measured
            || !slot.matches(banner, self.shown.scroll.serial)
            || button.disabled || button.busy || !self.shown.scroll.is_ready(button, now(cx))
        {
            return false;
        }
        if !button.confirm.is_empty() {
            let motion = app_kit::Theme::of(cx).motion;
            let patience = motion.confirm;
            let at = cx.background_executor().now();
            let pressed = pressed_at.unwrap_or(at);
            if self.shown.asking.as_deref() == Some(slot)
                && let Some(start) = self.shown.asked_at
                && pressed.saturating_duration_since(start) < patience
            {
                if pressed.saturating_duration_since(start) < motion.press_gap || at - start >= patience {
                    return false;
                }
            } else {
                let asked = Rc::new(slot.clone());
                self.shown.asking = Some(asked.clone());
                self.shown.asked_at = Some(at);
                self.shown.ignore_through = Some(at);
                self.shown.forget = Some(cx.spawn(async move |island, cx| {
                    cx.background_executor().timer(patience).await;
                    drop(island.update(cx, |island, cx| {
                        if island.shown.same_question(Some(&asked)) {
                            island.shown.asking = None;
                            island.shown.end_confirmation(cx.background_executor().now());
                            cx.notify();
                        }
                    }));
                }));
                cx.notify();
                return true;
            }
        }
        self.answer(&slot.plugin, &slot.id, &button.action, window, cx);
        true
    }

    pub(super) fn reset_card(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_read()
            && let Some(old) = &self.shown.of
            && self.desk.banners().banner(&old.plugin, &old.id).is_some()
        {
            self.host.banner_read(&old.plugin, &old.id, false, cx);
        }
        let serial = self.shown.scroll.serial.wrapping_add(1);
        self.shown = Shown {
            of: self.desk.banners().shown().cloned(),
            scroll: CardScroll { serial, ..CardScroll::default() },
            published: std::mem::take(&mut self.shown.published),
            ..Shown::default()
        };
    }

    fn sync_card(&mut self, cx: &mut Context<Self>) {
        let same = match self.desk.banners().shown() {
            Some(banner) => self.shown.same_request(banner),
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
        self.publish_targets(cx);
    }

    fn publish_targets(&mut self, cx: &mut Context<Self>) {
        if self.picture.is_some() {
            return;
        }
        let visible = self.visible_banner();
        let serial = visible.map(|_| self.shown.scroll.serial);
        if serial == self.shown.published.serial {
            return;
        }
        let mut targets = Vec::new();
        if let Some(banner) = visible {
            for (index, button) in banner.buttons.iter().enumerate() {
                if !button.disabled && !button.busy && !button.shortcut.is_empty() {
                    targets.push((index, CardKeyTarget::new(banner, self.shown.scroll.serial, index)));
                }
            }
        }
        let previous = &self.shown.published.targets;
        if !targets.is_empty() || !previous.is_empty() {
            let offered: Vec<_> = targets.iter().map(|(_, target)| target.clone()).collect();
            let keys_changed = previous.iter().map(|(_, target)| target.key())
                .ne(offered.iter().map(CardKeyTarget::key));
            self.host.card_targets(&offered, keys_changed, cx);
        }
        self.shown.published = Published { serial, targets, measured: false };
        if serial.is_none() {
            if self.shown.of.is_some() {
                self.shown.scroll.serial = self.shown.scroll.serial.wrapping_add(1);
                self.shown.unlock = None;
            }
            self.shown.asking = None;
            self.shown.asked_at = None;
            self.shown.forget = None;
        }
    }

    pub(super) fn turn_to_card(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        self.sync_card(cx);
        self.publish_targets(cx);
        let Some(banner) = self.desk.banners().shown() else { return };
        if self.shown.asking.as_ref().is_some_and(|slot| !slot.matches(banner, self.shown.scroll.serial)) {
            self.shown.asking = None;
            self.shown.forget = None;
        }
        self.shown.end_confirmation(cx.background_executor().now());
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
        let measured = cx.background_executor().now();
        self.shown.shown_at.get_or_insert(measured);
        if !self.shown.published.measured {
            self.shown.published.measured = true;
            self.shown.ignore_through = Some(measured);
        }
        let has_more = view.height > 0.0 && view.next_page().is_some();
        let changed = std::mem::replace(&mut self.shown.has_more, has_more) != has_more;
        if needs_reading && visible && !self.shown.is_read() && !has_more
            && self.shown.reading.look(view)
        {
            self.shown.scroll.read_at = Some(at);
            self.shown.read_at = Some(measured);
            if let Some(shown) = &self.shown.of {
                self.host.banner_read(&shown.plugin, &shown.id, true, cx);
            }
            cx.notify();
        } else if first || changed {
            cx.notify();
        }
    }
}
