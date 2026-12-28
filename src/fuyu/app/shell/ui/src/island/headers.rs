use app_kit::{Size, Theme, button::Button, popover::Popover, unit};
use app_shell_core::pages::layout::{Dock, Sides};
use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Styled, Window,
    div,
};

use super::Island;
use crate::{host::HeaderEntry, words::Word};

const MOST: usize = 4;

#[derive(Default)]
pub(super) struct Headers {
    entries: Vec<HeaderEntry>,
    seen: Vec<SharedString>,
    expanded: bool,
}

impl Island {
    pub fn set_headers(&mut self, headers: Vec<HeaderEntry>, cx: &mut Context<Self>) {
        self.headers.entries = headers;
        self.report_headers(cx);
        cx.notify();
    }

    pub(super) fn copy_headers(&mut self, other: &Self) {
        self.headers.entries.clone_from(&other.headers.entries);
    }

    fn headers_here(&self) -> Vec<&HeaderEntry> {
        let entries = &self.headers.entries;
        let here = |entry: &&HeaderEntry| {
            let active = self.active_entry();
            active.is_some_and(|page| entry.pages.contains(&page.key))
        };
        let everywhere = entries.iter().filter(|entry| entry.pages.is_empty());
        let shown = entries.iter().filter(here).chain(everywhere);
        shown.collect()
    }

    pub(crate) fn empty_pages(&self) -> (Word, Option<Word>) {
        let book = self.book();
        let mut hidden = false;
        let mut wings = Sides::default();
        for page in book.pages.iter().filter(|page| page.enabled) {
            if book.layout.is_hidden(&page.id) {
                hidden = true;
                continue;
            }
            match book.layout.dock(&page.id, book.sides) {
                Dock::Top => return (Word::NoPages, None),
                Dock::Left => wings.left = true,
                Dock::Right => wings.right = true,
            }
        }
        let location = match (wings.left, wings.right) {
            (true, true) => Word::PagesBoth,
            (true, false) => Word::PagesLeft,
            (false, true) => Word::PagesRight,
            (false, false) if hidden => return (Word::PagesHidden, Some(Word::ShowPagesHint)),
            (false, false) => return (Word::NoPages, Some(Word::NoPagesHint)),
        };
        (location, hidden.then_some(Word::OtherPagesHidden))
    }

    pub(crate) fn ask_settings(&self, cx: &mut App) {
        self.host.settings_wanted(cx);
    }

    pub(crate) fn ask_fresh_settings(&self, cx: &mut App) {
        self.host.fresh_settings_wanted(cx);
    }

    fn visible_slots(&self) -> usize {
        let size = self.panel_size();
        let usable = self.lines.notch().map_or(size.width, |notch| (size.width - notch.width) / 2.0);
        let width = usable / self.panel_scale() - if self.lines.notch().is_some() { 116.0 } else { 180.0 };
        ((width / 42.0).floor() as usize).min(MOST)
    }

    pub(super) fn draw_headers(&self, window: &mut Window, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let draw = |entry: &HeaderEntry| {
            let name = SharedString::from(format!("header {}", entry.key));
            let inside = self.host.header(entry, window, cx);
            div().id(name).child(inside).into_any_element()
        };
        let entries = self.headers_here();
        let count = self.visible_slots().min(entries.len());
        let mut shown: Vec<_> = entries[..count].iter().copied().map(draw).collect();
        if entries.len() > count {
            let extra: Vec<HeaderEntry> = entries[count..].iter().copied().cloned().collect();
            let host = self.host.clone();
            let name = Word::MoreHeaders.shared(Theme::of(cx).lang);
            let button = Button::icon_only("more-actions", "ellipsis", name.clone()).size(Size::S);
            let island = cx.weak_entity();
            let more = Popover::button("extra-actions", button, move |window, cx| {
                let rows = extra.iter().map(|entry| {
                    div().id(entry.key.clone()).child(host.header(entry, window, cx))
                });
                div().flex().flex_col().gap(unit(4.0)).children(rows).into_any_element()
            }).name(name).open(self.headers.expanded).on_open(move |open, _, cx| {
                drop(island.update(cx, |island, cx| {
                    island.headers.expanded = open && island.is_open();
                    island.report_headers(cx);
                    cx.notify();
                }));
            });
            shown.push(more.into_any_element());
        }
        shown
    }

    pub(super) fn drop_headers(&mut self, plugin: &str) {
        self.headers.entries.retain(|entry| entry.plugin != plugin);
    }

    pub(super) fn report_headers(&mut self, cx: &mut App) {
        self.report_center(cx);
        if !self.is_open() || self.is_hidden() || self.headers_here().len() <= self.visible_slots() {
            self.headers.expanded = false;
        }
        let showing: Vec<_> = if !self.is_hidden() && self.session.is_open() {
            let slots = if self.headers.expanded { usize::MAX } else { self.visible_slots() };
            let here = self.headers_here().into_iter().take(slots);
            here.map(|entry| entry.key.clone()).collect()
        } else {
            Vec::new()
        };
        if showing != self.headers.seen {
            self.host.headers_seen(&showing, cx);
            self.headers.seen = showing;
        }
    }
}
