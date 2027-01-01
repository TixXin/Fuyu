use std::{rc::Rc, time::Instant};

use app_shell_core::{
    arbiter::banner::{Banner, Button},
    open::reading::{Reading, View},
};
use gpui::{Bounds, Context, Pixels, Task, Window, point, px};

use super::Island;
use crate::{CardKeyTarget, banner::{AnswerKey, AnswerSlot, CardScroll}};

mod keys;
mod layer;
mod press;
mod tail;
use keys::Published;
use tail::Tail;

#[cfg(test)]
mod tests;

#[derive(Default)]
pub(super) struct Shown {
    of: Option<Banner>,
    pub(super) display: crate::AnswerDisplay,
    window: Option<gpui::AnyWindowHandle>,
    pub scroll: CardScroll,
    reading: Reading,
    tail: Tail,
    page_step: f64,
    published: Published,
    layer: layer::CardInput,
    read_at: Option<Instant>,
    ignore_through: Option<Instant>,
    pub has_more: bool,
    pub asking: Option<Rc<AnswerSlot>>,
    asked_at: Option<Instant>,
    held: Option<press::Held>,
    forget: Option<Task<()>>,
    unlock: Option<(Instant, Task<()>)>,
}

impl Shown {
    pub(super) fn renew_input(&mut self) {
        self.display = crate::AnswerDisplay::new();
        self.scroll.serial = self.scroll.serial.wrapping_add(1);
        self.scroll.query = None;
        self.published.measured = false;
        self.held = None;
        self.asking = None;
        self.asked_at = None;
        self.forget = None;
        self.unlock = None;
    }

    fn can_finish(&self) -> bool {
        self.of.as_ref().is_some_and(|card| !card.has_view || self.tail.ready())
    }

    pub fn is_read(&self) -> bool {
        self.reading.is_done() && self.can_finish()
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

    pub(super) fn put_question_away(&mut self, at: Instant) {
        self.asking = None;
        self.forget = None;
        self.end_confirmation(at);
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
        let start = if button.after_reading { self.read_at } else { self.scroll.shown_at };
        start.is_some_and(|start| pressed_at > start)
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
    pub(super) fn in_answer_window(&self, window: &Window) -> bool {
        let handle = Some(window.window_handle());
        self.picture.is_none() && self.window.get() == handle && self.relay != handle
            && self.shown.window == handle && self.shown.published.measured
            && self.measured_card().is_some_and(|banner| self.shown.same_request(banner))
    }

    pub(super) fn sync_targets(&mut self, cx: &mut Context<Self>) {
        let locked = self.visible_banner().filter(|banner| self.sent.locked(banner));
        if let Some(banner) = locked {
            self.shown.scroll.query = self.sent.answer_to(banner)
                .filter(|state| state.outcome() == Some(crate::AnswerOutcome::Unknown))
                .and_then(|state| state.request().cloned());
            self.shown.held = None;
            if !self.shown.published.targets.is_empty() {
                self.shown.published.targets.clear();
                self.host.card_targets(&[], true, cx);
            }
            self.shown.scroll.keys.clear();
        } else {
            self.shown.scroll.query = None;
            if self.visible_banner().is_none() && self.shown.window.take().is_some() {
                self.shown.renew_input();
            }
            self.publish_targets(cx);
        }
    }

    fn visible_banner(&self) -> Option<&Banner> {
        self.desk.banners().shown().filter(|_| !self.is_hidden() && self.draws_a_card())
    }

    pub(super) fn measured_card(&self) -> Option<&Banner> {
        self.visible_banner().filter(|banner| {
            self.shown.is_card(banner) && self.shown.scroll.shown_at.is_some()
        })
    }

    pub fn page_card(&mut self, cx: &mut Context<Self>) -> bool {
        if self.picture.is_some() || self.measured_card().is_none() {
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
        let Some((index, target)) = self.shown.published.targets.iter().find(|(index, target)| {
            target.key() == key && matches!(self.shown.scroll.keys.get(*index), Some(AnswerKey::Window(_)))
        }) else {
            return false;
        };
        let Some(button) = target.button(banner, self.shown.scroll.serial) else { return false };
        let slot = AnswerSlot::new(banner, self.shown.scroll.serial, *index, button);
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
        if self.picture.is_some() || !self.shown.published.measured {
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
        if !self.shown.published.accepts(self.host.as_ref(), target, self.shown.scroll.keys.get(index)) {
            return false;
        }
        let slot = AnswerSlot::new(banner, self.shown.scroll.serial, index, button);
        if self.observe_card_input(window, cx) {
            return false;
        }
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
        if button.disabled || button.busy || !self.reading_current(cx)
            || self.measured_card().is_some_and(|banner| self.sent.locked(banner))
        {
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

    fn press_answer(
        &mut self,
        slot: &AnswerSlot,
        question: Option<&Rc<AnswerSlot>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.shown.same_question(question) && self.reading_current(cx) {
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
        let at = cx.background_executor().now();
        let pressed = pressed_at.unwrap_or(at);
        if self.picture.is_some() || !self.shown.published.measured
            || self.sent.locked(banner)
            || (self.request_card(banner).is_some() && !self.in_answer_window(window))
            || !self.shown.same_request(banner) || !slot.matches(banner, self.shown.scroll.serial)
            || (button.after_reading && !self.shown.is_read())
            || button.disabled || button.busy || !self.shown.scroll.is_ready(button, pressed)
        {
            return false;
        }
        if !button.confirm.is_empty() {
            let motion = app_kit::Theme::of(cx).motion;
            let patience = motion.confirm;
            if self.shown.asking.as_deref() == Some(slot)
                && let Some(start) = self.shown.asked_at
                && pressed.saturating_duration_since(start) < patience
            {
                if pressed.saturating_duration_since(start) < motion.press_gap || at - start >= patience {
                    return false;
                }
            } else {
                let asked = Rc::new(slot.clone());
                self.shown.held = None;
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
        self.submit_slot(slot, window, cx)
    }

    pub(super) fn reset_card(&mut self, cx: &mut Context<Self>) {
        if self.shown.is_read() {
            self.report_reading(false, cx);
        }
        let serial = self.shown.scroll.serial.wrapping_add(1);
        self.shown = Shown {
            of: self.desk.banners().shown().cloned(),
            scroll: CardScroll { serial, ..CardScroll::default() },
            tail: self.shown.tail.next_card(),
            published: std::mem::take(&mut self.shown.published),
            ..Shown::default()
        };
        if self.picture.is_some() && let Some(banner) = self.shown.of.as_ref() {
            self.shown.scroll.keys = banner.buttons.iter()
                .map(|button| AnswerKey::hint(&button.shortcut)).collect();
        }
    }

    fn sync_card(&mut self, cx: &mut Context<Self>) {
        let same = match self.desk.banners().shown() {
            Some(banner) => self.shown.same_request(banner),
            None => self.shown.of.is_none(),
        };
        if !same {
            self.reset_card(cx);
        }
        self.sync_reading(cx);
    }

    pub(super) fn report_keys(&mut self, cx: &mut Context<Self>) {
        self.sync_card(cx);
        let shown = self.visible_banner();
        self.host.banner_seen(shown.map(|banner| (banner.plugin.as_str(), banner.id.as_str())), cx);
        self.sync_targets(cx);
    }

    pub(super) fn turn_to_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_card(cx);
        let handle = window.window_handle();
        if self.visible_banner().is_some()
            && self.shown.window.replace(handle).is_some_and(|old| old != handle)
        {
            self.shown.renew_input();
        }
        self.sync_targets(cx);
        let Some(banner) = self.desk.banners().shown() else { return };
        if self.shown.asking.as_ref().is_some_and(|slot| !slot.matches(banner, self.shown.scroll.serial)) {
            self.shown.asking = None;
            self.shown.forget = None;
        }
        let at = cx.background_executor().now();
        self.shown.end_confirmation(at);
        let next = banner.buttons.iter()
            .filter_map(|button| self.shown.scroll.ready_at(button))
            .filter(|until| *until > at)
            .min();
        if self.shown.unlock.as_ref().map(|(until, _)| *until) != next {
            let serial = self.shown.scroll.serial;
            self.shown.unlock = next.map(|until| {
                let timer = cx.background_executor().timer(until - at);
                let wake = cx.spawn(async move |island, cx| {
                    timer.await;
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
        if serial != self.shown.scroll.serial || height <= 0.0 || !self.reading_current(cx) {
            return;
        }
        let Some(banner) = self.visible_banner() else { return };
        if !self.shown.is_card(banner) {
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
        let (visible_height, visible) = if scrollable {
            let bounds = self.shown.scroll.handle.bounds();
            let area = bounds.intersect(&clip).size;
            let seen = f64::from(f32::from(area.height)).max(0.0);
            (seen, seen > 0.0 && seen + 1.0 >= view.height && area.width > px(0.0))
        } else {
            (0.0, true)
        };
        self.shown.page_step = visible_height - line.min(visible_height * 0.5);
        let first = self.shown.scroll.shown_at.is_none();
        let measured = cx.background_executor().now();
        self.shown.scroll.shown_at.get_or_insert(measured);
        if !self.shown.published.measured {
            self.shown.published.measured = true;
            self.shown.ignore_through = Some(measured);
        }
        let has_more = view.height > 0.0 && view.next_page().is_some();
        let changed = std::mem::replace(&mut self.shown.has_more, has_more) != has_more;
        if self.picture.is_none() && needs_reading && visible && !has_more
            && self.shown.can_finish() && !self.shown.reading.is_done()
            && self.shown.reading.look(view)
        {
            self.shown.read_at = Some(measured);
            self.shown.scroll.read_at = self.shown.read_at;
            self.report_reading(true, cx);
            cx.notify();
        } else if first || changed {
            cx.notify();
        }
    }
}
