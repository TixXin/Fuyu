use app_kit::{Theme, stack::Stack, text::Text};
use gpui::{AnyElement, Context, IntoElement, ParentElement};

use super::SettingsWindow;
use crate::{Word, pages::{self, DESKTOP, TRAY, WINGS}};

impl SettingsWindow {
    pub(super) fn layout(&self, _: &Theme, cx: &mut Context<Self>) -> AnyElement {
        let empty = self.facts.pages.is_empty() && self.facts.bar.is_empty()
            && self.facts.widgets.is_empty() && self.tray_cards.is_empty();
        let hint = if empty { Word::NoLayout } else { Word::LayoutHint };
        let links = ["panel", "bar", DESKTOP, WINGS, TRAY].into_iter()
            .filter_map(pages::find)
            .map(|page| self.link(page.id, page.title(self.lang), cx).icon(page.icon));
        Stack::new("layout")
            .child(Text::plain("hint", hint.shared(self.lang)))
            .children(links)
            .into_any_element()
    }
}
