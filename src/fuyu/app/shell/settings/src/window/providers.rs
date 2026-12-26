use app_kit::{Theme, empty::{Empty, EmptyKind}};
use gpui::{AnyElement, Context, IntoElement};

use super::SettingsWindow;
use crate::{Word, pages::MARKET};

impl SettingsWindow {
    pub(super) fn providers(&self, _: &Theme, cx: &mut Context<Self>) -> AnyElement {
        if !self.shown().sections(&self.now()).is_empty() {
            return self.form.clone().into_any_element();
        }
        Empty::new("handlers", EmptyKind::Nothing, Word::NoHandlers.shared(self.lang))
            .icon("arrow-left-right")
            .action(self.link(MARKET, Word::BrowseMarket.shared(self.lang), cx))
            .into_any_element()
    }
}
