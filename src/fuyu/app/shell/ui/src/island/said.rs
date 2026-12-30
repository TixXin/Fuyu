mod hidden;

use app_kit::{Theme, toast::Toast};
use app_shell_core::arbiter::banner::Banner;
use gpui::{AnyElement, Context, FocusHandle, Task, Window};

use super::Island;
use crate::host::Notice;

const BY_THE_ISLAND: &str = "";

pub(super) struct Said {
    toast: Toast,
    card_id: String,
    floor: Option<FocusHandle>,
    _goes: Task<()>,
}

impl Island {
    pub fn say(&mut self, toast: Toast, window: &mut Window, cx: &mut Context<Self>) {
        if self.relay == Some(window.window_handle()) {
            return;
        }
        let serial = self.away.toast_serial.wrapping_add(1);
        self.away.toast_serial = serial;
        let stay = toast.time();
        let goes = cx.spawn_in(window, async move |island, cx| {
            cx.background_executor().timer(stay).await;
            drop(island.update_in(cx, |island, window, cx| {
                if island.away.toast_serial == serial {
                    island.unsay(window, cx);
                }
            }));
        });
        let (card_id, floor) = if self.is_hidden() {
            self.away.redraw_hidden = true;
            (format!("hidden-toast-{serial}"), Some(cx.focus_handle()))
        } else {
            (toast.id.to_string(), None)
        };
        self.said = Some(Said { toast, card_id, floor, _goes: goes });
        self.changed(window, cx);
    }

    pub(crate) fn unsay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let card = self.said_as_a_card();
        if self.said.take().is_none() {
            return;
        }
        if self.is_hidden() {
            self.away.redraw_hidden = true;
            self.appear(false, window, cx);
        } else if card.is_some() {
            self.leaving = card;
        }
        self.changed(window, cx);
    }

    fn something_is_open(&self) -> bool {
        !self.is_hidden() && (self.is_open() || self.shows_card() || self.lists_more())
    }

    pub(super) fn said_is(&self, plugin: &str, id: &str) -> bool {
        plugin == BY_THE_ISLAND && self.said.as_ref().is_some_and(|said| said.card_id == id)
    }

    pub(super) fn is_saying(&self, id: &str) -> bool {
        self.said.as_ref().is_some_and(|said| said.toast.id == id)
    }

    pub(super) fn said_as_a_card(&self) -> Option<Notice> {
        let said = self.said.as_ref().filter(|_| !self.something_is_open())?;
        Some(Notice {
            banner: Banner {
                plugin: BY_THE_ISLAND.to_owned(),
                id: said.card_id.clone(),
                title: said.toast.words.to_string(),
                ..Banner::default()
            },
            icon: said.toast.icon.clone(),
            tone: said.toast.tone,
            ..Notice::default()
        })
    }

    pub(super) fn said_over(&self, theme: &Theme) -> Option<AnyElement> {
        let said = self.said.as_ref().filter(|_| self.something_is_open())?;
        Some(said.toast.laid_over(theme))
    }
}
