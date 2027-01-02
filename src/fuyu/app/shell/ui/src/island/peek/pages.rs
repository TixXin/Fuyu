use app_kit::Lang;
use app_shell_core::{
    arbiter::{form::BRIEF_MS, lane::Lane},
    bar::peek::{PAGE_SIDE, PAGE_WIDTH},
    pages::{
        layout::Step,
        wheel::{Scroll, Wheel},
    },
};
use gpui::{App, Context, ScrollDelta, ScrollEvent, Size, Window, size};

use super::{Face, Island, now};
use crate::{
    peek::Dot,
    words::{Word, glance_page},
};

const CARD_WHEEL: f64 = 4.0;

impl Island {
    pub fn set_own_pages(&mut self, own: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.peek.pages.set(own) {
            self.sync_hover_entries(cx);
            self.changed(window, cx);
        }
    }

    pub fn glance_room(&self) -> Size<f32> {
        size((PAGE_WIDTH - 2.0 * PAGE_SIDE) as f32, self.settings.peek.page_height() as f32)
    }

    pub(in crate::island) fn is_glance_paged(&self) -> bool {
        self.peek.pages.is_paged()
    }

    pub(super) fn cards_together(&self) -> usize {
        self.settings.peek.columns() * self.card_lines()
    }

    pub(super) fn card_lines(&self) -> usize {
        if self.peek.pages.is_paged() { 2 * usize::from(self.settings.peek.rows) } else { 1 }
    }

    pub(super) fn peek_drawer_height(&self) -> f64 {
        if self.peek.pages.is_paged() { self.settings.peek.paged_drawer() } else { self.settings.peek.drawer() }
    }

    pub(super) fn own_page(&self) -> Option<usize> {
        self.peek.pages.at().checked_sub(1)
    }

    pub(super) fn open_glance_page(&mut self, at: f64) {
        if self.peek.open {
            return;
        }
        let waits = self.has_missed()
            || self.peek.entries.iter().any(|entry| {
                (super::super::tags::is_tag(&entry.key) && entry.lane == Lane::NeedsYou)
                    || (!self.settings.peek.hidden.iter().any(|id| id == entry.plugin.as_ref())
                        && self.is_entry_urgent(entry, at).0)
            });
        self.peek.pages.open(waits);
        self.peek.wheel = Wheel::default();
    }

    pub(in crate::island) fn show_now(&mut self, at: f64) {
        self.open_peek_now(at);
        self.peek.pages.open(true);
        self.peek.asked = true;
        if !self.session.is_hovering() {
            self.peek.close_at = Some(at + BRIEF_MS);
        }
    }

    pub(crate) fn card_scrolled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) {
        let down = -f64::from(f32::from(event.delta.pixel_delta(window.line_height()).y));
        let Some(banner) = self.desk.banners().shown().filter(|banner| !banner.stays() && !banner.has_view) else { return };
        if down < CARD_WHEEL || self.face != Face::Card || self.picture.is_some() || !self.keeps_bar_over_card() {
            return;
        }
        let (plugin, id) = (banner.plugin.clone(), banner.id.clone());
        if let Some(notice) = self.notices.iter().find(|one| one.banner.is(&plugin, &id)).cloned() {
            self.keep_missed(&notice);
        }
        self.touch_card(true);
        let told = self.desk.fold_in(&plugin, &id, now(cx));
        self.hear(told, cx);
        self.sync_hover_entries(cx);
        self.show_now(now(cx));
        self.changed(window, cx);
    }

    pub(super) fn page_dots(&self, lang: Lang) -> Vec<Dot> {
        let count = self.peek.pages.count();
        (0..count)
            .map(|turn| Dot {
                turn,
                title: if turn == 0 { Word::Now.shared(lang) } else { glance_page(turn + 1, count, lang) },
                active: turn == self.peek.pages.at(),
            })
            .collect()
    }

    pub(super) fn turn_glance(&mut self, to: usize, window: &mut Window, cx: &mut Context<Self>) {
        if self.peek.pages.turn(to) {
            self.peek.hovered_item = None;
            self.changed(window, cx);
        }
    }

    pub fn go_glance(&mut self, page: usize, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_glance(page, window, cx);
    }

    pub(crate) fn step_glance(&mut self, forward: bool, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.wanted_face() != Face::Peek || !self.peek.pages.step(forward) {
            return false;
        }
        self.peek.hovered_item = None;
        self.changed(window, cx);
        true
    }

    pub(super) fn glance_scrolled(&mut self, event: &ScrollEvent, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let scroll = match event.delta {
            ScrollDelta::Pixels(delta) => Scroll::Pixels {
                x: -f64::from(f32::from(delta.x)),
                y: -f64::from(f32::from(delta.y)),
            },
            ScrollDelta::Lines(delta) => Scroll::Lines { x: -f64::from(delta.x), y: -f64::from(delta.y) },
        };
        let phase = super::super::touch_phase(event.touch_phase);
        if let Some(step) = self.peek.wheel.feed_phase(scroll, phase, f64::from(window.scale_factor()), now(cx)) {
            let moved = self.step_glance(step == Step::Forward, window, cx);
            if !moved && step == Step::Back && scroll.is_down_or_up() {
                self.dismiss_peek(window, cx);
            }
        }
        true
    }

    pub(in crate::island) fn report_glance(&mut self, cx: &mut App) {
        let shows = self.picture.is_none() && !self.is_hidden()
            && (self.wanted_face() == Face::Peek
                || self.face == Face::Peek
                || self.big == Face::Peek && self.morph.as_ref().is_some_and(|morph| !morph.done(now(cx))));
        let seen = self.own_page().filter(|_| shows);
        if seen != self.peek.own_seen {
            self.peek.own_seen = seen;
            self.host.glance_seen(seen, cx);
        }
    }

    pub(crate) fn glance_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dismiss_peek(window, cx);
        self.host.arrange_glance(cx);
    }
}
