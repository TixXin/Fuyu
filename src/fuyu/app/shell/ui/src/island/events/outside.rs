use app_shell_core::arbiter::banner::Banner;
use gpui::{AnyWindowHandle, Window};

use super::{Face, Island, cover::{Page, PanelFrame, page_id}};
use crate::host::PageEntry;

#[derive(PartialEq, Eq)]
enum Surface {
    Panel(Option<Page>, Option<(AnyWindowHandle, bool)>),
    More,
    Peek,
    Notice(Face),
}

#[derive(Default)]
pub(in crate::island) struct OutsidePresses {
    listening: bool,
    surface: Option<Surface>,
    notice: Option<(String, String, u64)>,
    pub(super) panel: Option<PanelFrame>,
}

impl OutsidePresses {
    pub(super) fn page_ended(&mut self) {
        self.panel = None;
        if matches!(self.surface, Some(Surface::Panel(..))) {
            self.surface = None;
        }
    }

    fn matches(&self, surface: &Surface, notice: Option<&Banner>) -> bool {
        self.surface.as_ref() == Some(surface) && match (&self.notice, notice) {
            (Some((plugin, id, revision)), Some(banner)) => {
                banner.is(plugin, id) && banner.revision == *revision
            }
            (None, None) => true,
            _ => false,
        }
    }
}

impl Island {
    pub(in crate::island) fn showing_page(&self) -> Option<&PageEntry> {
        if self.is_hidden() || !self.is_open() {
            return None;
        }
        self.active_entry()
    }

    fn outside_target(&self) -> Option<(Surface, Option<&Banner>)> {
        if self.is_hidden() || self.picture.is_some() {
            return None;
        }
        let page = self.showing_page();
        if page.map(|page| &page.key) != self.seen.as_ref() {
            return None;
        }
        let notice = self.desk.banners().shown().filter(|banner| !banner.stays());
        let surface = if self.is_open() {
            Surface::Panel(page.map(page_id), self.outside.panel.as_ref().map(PanelFrame::target))
        } else if self.lists_more() {
            Surface::More
        } else if self.shows_peek() {
            Surface::Peek
        } else {
            notice?;
            Surface::Notice(self.wanted_face())
        };
        Some((surface, notice))
    }

    pub(in crate::island) fn follow_presses(&mut self) {
        if self.outside.panel.as_ref().is_some_and(|frame| !frame.belongs_to(self)) {
            self.outside.panel = None;
        }
        let Some(signals) = self.seat.as_ref().and_then(|seat| seat.signals.as_ref()) else { return };
        let Some((surface, notice)) = self.outside_target() else {
            if std::mem::take(&mut self.outside).listening {
                signals.follow_presses(false);
            }
            return;
        };
        if self.outside.listening {
            if self.outside.matches(&surface, notice) {
                return;
            }
            signals.retarget_presses();
        } else if !signals.follow_presses(true) {
            return;
        }
        self.outside.notice = notice.map(|banner| (banner.plugin.clone(), banner.id.clone(), banner.revision));
        self.outside.listening = true;
        self.outside.surface = Some(surface);
    }

    pub(super) fn owns_press_window(&self, window: AnyWindowHandle) -> bool {
        !self.is_hidden() && self.picture.is_none() && self.window.get() == Some(window) && self.relay != Some(window)
    }

    pub(crate) fn accepts_presses(&self, window: &Window) -> bool {
        self.outside.listening
            && self.owns_press_window(window.window_handle())
            && self.drawn.is_some()
            && self.outside_target().is_some_and(|(surface, notice)| self.outside.matches(&surface, notice))
    }
}
