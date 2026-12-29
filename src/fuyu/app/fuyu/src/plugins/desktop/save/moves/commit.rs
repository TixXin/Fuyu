use app_kernel::Kernel;
use app_shell_core::desktop::{cards::Card, settings::Saved};
use app_shell_settings::{DesktopSave, Source};

use super::{Geometry, Move, Moves, Owner, continuing, same_card, unique};

impl Move {
    fn permits(&self, kernel: &Kernel, card: &Card) -> bool {
        match &self.owner {
            Owner::Drag(origin) => origin.guarded(kernel, card, || true),
            Owner::Rejected => false,
            Owner::Observed(_) => kernel.try_with_installed_providers([card.plugin.as_str()].into(), || {
                self.still_owned(kernel, &kernel.plugin_states(), card)
            }).unwrap_or(false),
        }
    }

    fn accepts(&self, before: &Card, after: &Card, raw: &Saved) -> bool {
        !raw.settings.locked && same_card(before, after)
            && self.before.matches(before) && self.after.matches(after)
            && unique(raw, &before.id).is_some_and(|now| {
                continuing(before, now) && now.home == before.home
                    && now.frame.is_good() && now.frame.sized() == before.frame
            })
    }
}

impl Moves {
    pub(in super::super) fn checked(
        &self,
        kernel: Option<&Kernel>,
        original: &Saved,
        layout: &Saved,
        raw: Option<&Saved>,
    ) -> Saved {
        let mut checked = layout.clone();
        for card in &mut checked.cards.items {
            let Some(movement) = self.0.get(&card.id) else { continue };
            let Some(before) = unique(original, &card.id) else { continue };
            if original.settings.locked || unique(layout, &card.id).is_none()
                || !raw.is_some_and(|raw| movement.accepts(before, card, raw))
                || !kernel.is_some_and(|kernel| movement.permits(kernel, before))
            {
                Geometry::of(before).put(card);
            }
        }
        if self.0.len() > 1 && let Some(kernel) = kernel {
            let states = kernel.plugin_states();
            for card in &mut checked.cards.items {
                if let Some(movement) = self.0.get(&card.id)
                    && movement.after.matches(card)
                    && let Some(before) = unique(original, &card.id)
                    && !movement.still_owned(kernel, &states, before)
                {
                    Geometry::of(before).put(card);
                }
            }
        }
        checked
    }

    pub(in super::super) fn commit(
        &mut self,
        store: &dyn Source,
        kernel: Option<&Kernel>,
        original: &Saved,
        layout: &mut Saved,
    ) -> Result<DesktopSave, String> {
        if self.is_empty() {
            return store.set_desktop_from(original, layout);
        }
        let (raw, trouble) = store.desktop_before_cleanup();
        *layout = self.checked(kernel, original, layout, trouble.is_none().then_some(&raw));
        let result = if layout == original {
            trouble.map_or(Ok(DesktopSave::Conflict), Err)
        } else {
            store.set_desktop_from(original, layout)
        };
        self.0.retain(|id, movement| !unique(layout, id).is_some_and(|card| movement.after.matches(card)));
        result
    }

    pub(in super::super) fn discard_rejected(&mut self, rejected: &Self, sent: &Saved, visible: &mut Saved) {
        for card in &mut visible.cards.items {
            let Some(skipped) = rejected.0.get(&card.id) else { continue };
            let Some(base) = unique(sent, &card.id).filter(|old| same_card(old, card)) else { continue };
            if skipped.after.matches(card) {
                Geometry::of(base).put(card);
            } else if let Some(next) = self.0.get_mut(&card.id)
                && next.before == skipped.after && next.after.matches(card)
            {
                next.before = Geometry::of(base);
            }
        }
    }
}
