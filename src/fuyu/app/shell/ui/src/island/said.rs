use app_kit::{Theme, toast::Toast};
use app_shell_core::arbiter::banner::Banner;
use gpui::{AnyElement, Context, Task, Window};

use super::Island;
use crate::host::Notice;

const BY_THE_ISLAND: &str = "";

pub(super) struct Said {
    toast: Toast,
    _goes: Task<()>,
}

impl Island {
    pub fn say(&mut self, toast: Toast, window: &mut Window, cx: &mut Context<Self>) {
        let stay = toast.time();
        let goes = cx.spawn_in(window, async move |island, cx| {
            cx.background_executor().timer(stay).await;
            drop(island.update_in(cx, Self::unsay));
        });
        self.said = Some(Said { toast, _goes: goes });
        if self.is_hidden() {
            self.appear(true, window, cx);
        }
        self.changed(window, cx);
    }

    pub(crate) fn unsay(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let card = self.said_as_a_card();
        if self.said.take().is_none() {
            return;
        }
        if card.is_some() {
            self.leaving = card;
        }
        if self.is_hidden() {
            self.appear(false, window, cx);
        }
        self.changed(window, cx);
    }

    fn something_is_open(&self) -> bool {
        self.is_open() || self.shows_card() || self.lists_more()
    }

    pub(super) fn said_is(&self, plugin: &str, id: &str) -> bool {
        plugin == BY_THE_ISLAND && self.is_saying(id)
    }

    pub(super) fn is_saying(&self, id: &str) -> bool {
        self.said.as_ref().is_some_and(|said| said.toast.id == id)
    }

    pub(super) fn said_as_a_card(&self) -> Option<Notice> {
        let said = self.said.as_ref().filter(|_| !self.something_is_open())?;
        Some(Notice {
            banner: Banner {
                plugin: BY_THE_ISLAND.to_owned(),
                id: said.toast.id.to_string(),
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
