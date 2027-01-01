use gpui::{AnyWindowHandle, App, SharedString};

use super::TrayCard;

type Changed = Box<dyn Fn(&[String], &mut App)>;

#[derive(Default)]
pub(super) struct Selection {
    pub(super) presented: Option<AnyWindowHandle>,
    changed: Option<Changed>,
}

impl TrayCard {
    pub fn card_selection(&self, cx: &App) -> Option<(AnyWindowHandle, &[String], &[SharedString])> {
        let window = self.selection.presented?;
        if !self.is_open(cx) || self.window.get() != Some(window) {
            return None;
        }
        Some((window, &self.settings.cards, &self.seen))
    }

    pub fn on_card_selection(&mut self, changed: impl Fn(&[String], &mut App) + 'static) {
        self.selection.changed = Some(Box::new(changed));
    }

    pub(super) fn tell_selection(&self, cx: &mut App) {
        if let Some(changed) = &self.selection.changed {
            let selected = self.card_selection(cx).map_or(&[][..], |(_, selected, _)| selected);
            changed(selected, cx);
        }
    }
}
