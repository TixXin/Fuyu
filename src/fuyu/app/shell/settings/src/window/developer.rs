use app_kit::{Theme, empty::{Empty, EmptyKind}};
use gpui::{AnyElement, Context, IntoElement};

use super::SettingsWindow;
use crate::{Word, pages::TROUBLE};

impl SettingsWindow {
    pub(super) fn developer(&self, _: &Theme, cx: &mut Context<Self>) -> AnyElement {
        Empty::new("developer", EmptyKind::Nothing, Word::NoDeveloper.shared(self.lang))
            .icon("code-xml")
            .hint(Word::DeveloperHint.shared(self.lang))
            .action(self.link(TROUBLE, Word::Diagnostics.shared(self.lang), cx))
            .into_any_element()
    }
}
