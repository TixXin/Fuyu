use app_shell_core::open::reading::{Reading, View};
use gpui::{Context, ScrollHandle, Window, point, px};

use super::Island;

#[derive(Default)]
pub(super) struct Shown {
    of: Option<(String, String)>,
    pub scroll: ScrollHandle,
    reading: Reading,
    pub has_more: bool,
}

impl Shown {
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

    pub(super) fn turn_to_card(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let shown = self.desk.banners().shown();
        let of = shown.map(|banner| (banner.plugin.clone(), banner.id.clone()));
        if of != self.shown.of {
            self.shown = Shown {
                of,
                ..Shown::default()
            };
        }
        if self.shown.of.is_some() {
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
        if let Some((plugin, id)) = &self.shown.of {
            let done = self.shown.reading.is_done();
            self.host.banner_read(plugin, id, done, cx);
        }
    }
}
