use app_shell_core::pages::{book::Book, layout::Sides};
use gpui::{Context, ScrollHandle};

use super::Island;

impl Island {
    pub(super) fn refresh_side_pages(&mut self, previous: Sides, cx: &mut Context<Self>) {
        let book = self.book();
        let before = Book { sides: previous, ..book };
        let mut docked = book.layout.docks.keys();
        if !docked.any(|key| before.is_shown(key) != book.is_shown(key)) {
            return;
        }
        if self.popups.is_open() && let Some(handle) = self.window.get() {
            let popups = self.popups.clone();
            cx.defer(move |cx| {
                drop(handle.update(cx, |_, window, cx| popups.close_all(window, cx)));
            });
        }
        let keep = self.active.as_deref().is_some_and(|key| book.is_shown(key));
        self.paging = Default::default();
        if !keep {
            self.active = self.first_page();
            self.scroll = ScrollHandle::new();
            self.resize.close_menu();
            self.report_page(cx);
            self.refresh_waits(cx);
        }
    }
}
