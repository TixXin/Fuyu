use app_shell_core::pages::size::PanelSize;
use gpui::{AnyWindowHandle, SharedString, Window};

use super::{Face, Island};
use crate::host::{PageEntry, Standing};

pub(super) type Page = (SharedString, SharedString, Standing);

pub(super) fn page_id(page: &PageEntry) -> Page {
    (page.plugin.clone(), page.key.clone(), page.standing)
}

pub(super) struct PanelFrame {
    window: AnyWindowHandle,
    page: Option<Page>,
    body: bool,
    size: PanelSize,
    card: Option<u64>,
}

impl PanelFrame {
    pub(super) fn target(&self) -> (AnyWindowHandle, bool) {
        (self.window, self.body)
    }

    pub(super) fn belongs_to(&self, island: &Island) -> bool {
        island.is_open()
            && island.owns_press_window(self.window)
            && island.active_entry().map(page_id) == self.page
            && self.page.as_ref().map(|(_, key, _)| key) == island.seen.as_ref()
    }
}

impl Island {
    fn panel_card(&self) -> Option<u64> {
        self.desk.banners().shown().map(|_| self.shown.scroll.serial)
    }

    pub(in crate::island) fn panel_drawn(&mut self, window: &Window, panel: Option<(PanelSize, bool)>) {
        let frame = panel
            .filter(|_| self.face == Face::Panel && self.picture.is_none())
            .map(|(size, body)| PanelFrame {
                window: window.window_handle(),
                page: self.active_entry().map(page_id),
                body,
                size,
                card: self.panel_card(),
            });
        let previous = self.outside.panel.as_ref().map(PanelFrame::target);
        let current = frame.as_ref().map(PanelFrame::target);
        self.outside.panel = frame;
        if previous != current {
            self.follow_presses();
        }
    }

    pub(super) fn current_panel_body(&self) -> Option<bool> {
        let frame = self.outside.panel.as_ref()?;
        if !frame.belongs_to(self) || frame.size != self.panel_size() || frame.card != self.panel_card() {
            return None;
        }
        Some(frame.body && matches!(frame.page, Some((_, _, Standing::Ready))))
    }
}
