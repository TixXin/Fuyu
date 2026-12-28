use app_shell_core::arbiter::banner::Banner;
use gpui::{SharedString, Window};

use super::{Face, Island};
use crate::host::{PageEntry, Standing};

#[derive(PartialEq, Eq)]
enum Surface {
    Panel(Option<(SharedString, SharedString, Standing)>),
    More,
    Peek,
    Notice(Face),
}

#[derive(Default)]
pub(in crate::island) struct OutsidePresses {
    listening: bool,
    surface: Option<Surface>,
    notice: Option<(String, String, u64)>,
}

impl OutsidePresses {
    pub(super) fn page_ended(&mut self) {
        if matches!(self.surface, Some(Surface::Panel(_))) {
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
        if self.is_hidden() {
            return None;
        }
        let page = self.showing_page();
        if page.map(|page| &page.key) != self.seen.as_ref() {
            return None;
        }
        let notice = self.desk.banners().shown().filter(|banner| !banner.stays());
        let surface = if self.is_open() {
            Surface::Panel(page.map(|page| (page.plugin.clone(), page.key.clone(), page.standing)))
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
        self.outside = OutsidePresses {
            listening: true,
            surface: Some(surface),
            notice: notice.map(|banner| (banner.plugin.clone(), banner.id.clone(), banner.revision)),
        };
    }

    pub(crate) fn accepts_presses(&self, window: &Window) -> bool {
        self.outside.listening
            && self.window.get() == Some(window.window_handle())
            && self.relay != Some(window.window_handle())
            && self.drawn.is_some()
            && self.outside_target().is_some_and(|(surface, notice)| self.outside.matches(&surface, notice))
    }
}
