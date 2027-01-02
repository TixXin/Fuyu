use app_shell_core::desktop::plan;
use gpui::Context;

use super::{Desktop, DesktopDeed, WidgetSize};

impl Desktop {
    pub(super) fn place_new(&mut self, cx: &mut Context<Self>) {
        if !self.is_ready || self.awaiting_desks || self.grounds.is_empty() {
            return;
        }
        let waiting: Vec<_> = self
            .cards
            .items
            .iter()
            .filter(|card| !card.frame.is_good())
            .filter_map(|card| {
                let kind = self.kind(&card.plugin, &card.widget)?;
                let size = WidgetSize::usual(kind.offered()).unwrap_or_default();
                Some((card.id.clone(), size))
            })
            .collect();
        if waiting.is_empty() {
            return;
        }
        let cursor = (self.eyes.cursor)().map(|at| (at.x, at.y));
        let mut changed = false;
        for (id, size) in waiting {
            if plan::place_new(&mut self.cards, &self.grounds, &id, size, cursor) {
                self.pending_adds.retain(|pending| pending != &id);
                changed = true;
            }
        }
        if changed {
            self.tell(DesktopDeed::Changed(self.cards.clone()), cx);
        }
    }
}
