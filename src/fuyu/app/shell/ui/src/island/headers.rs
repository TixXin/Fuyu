use gpui::{
    AnyElement, App, Context, InteractiveElement, IntoElement, ParentElement, SharedString, Window,
    div,
};

use super::Island;
use crate::host::HeaderEntry;

const MOST: usize = 4;

#[derive(Default)]
pub(super) struct Headers {
    entries: Vec<HeaderEntry>,
    seen: Vec<SharedString>,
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
        shown.take(MOST).collect()
    }

    pub(crate) fn ask_settings(&self, cx: &mut App) {
        self.host.settings_wanted(cx);
    }

    pub(crate) fn ask_fresh_settings(&self, cx: &mut App) {
        self.host.fresh_settings_wanted(cx);
    }

    pub(super) fn draw_headers(&self, window: &mut Window, cx: &mut App) -> Vec<AnyElement> {
        let draw = |entry: &HeaderEntry| {
            let name = SharedString::from(format!("header {}", entry.key));
            let inside = self.host.header(entry, window, cx);
            div().id(name).child(inside).into_any_element()
        };
        self.headers_here().into_iter().map(draw).collect()
    }

    pub(super) fn drop_headers(&mut self, plugin: &str) {
        self.headers.entries.retain(|entry| entry.plugin != plugin);
    }

    pub(super) fn report_headers(&mut self, cx: &mut App) {
        let showing: Vec<_> = if self.session.is_open() {
            let here = self.headers_here().into_iter();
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
