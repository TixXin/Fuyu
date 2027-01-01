use std::{collections::BTreeMap, sync::{Arc, Weak}};

use app_shell_core::desktop::{cards::Card, settings::Saved};

use super::{super::moves::continuing, unique};

#[derive(Default)]
pub(in super::super) struct Instances(BTreeMap<String, Arc<()>>, BTreeMap<String, Card>);

impl Instances {
    pub(in super::super) fn bind(&self, id: &str) -> Option<Weak<()>> {
        self.0.get(id).map(Arc::downgrade)
    }

    pub(super) fn returned(&self, id: &str) -> Option<&Card> {
        self.1.get(id)
    }

    fn forget_returned(&mut self) {
        self.1.retain(|id, _| self.0.contains_key(id));
    }

    pub(in super::super) fn complete(&self, saved: &Saved) -> bool {
        saved.cards.items.iter().all(|card| self.0.contains_key(&card.id))
    }

    pub(super) fn retire_missing(&mut self, confirmed: &Saved, saved: &Saved) {
        self.0.retain(|id, _| {
            unique(confirmed, id).zip(unique(saved, id)).is_some_and(|(before, now)| continuing(before, now))
        });
        self.forget_returned();
    }

    pub(in super::super) fn confirm(&mut self, confirmed: Option<&Saved>, saved: &Saved) {
        if let Some(confirmed) = confirmed {
            self.retire_missing(confirmed, saved);
        }
        for card in &saved.cards.items {
            if unique(saved, &card.id).is_some() {
                self.0.entry(card.id.clone()).or_default();
            }
        }
        self.1.clear();
    }

    pub(in super::super) fn receive(&mut self, confirmed: &Saved, visible: &Saved, saved: &Saved) {
        self.retire_missing(confirmed, saved);
        for card in &saved.cards.items {
            let id = &card.id;
            if !self.0.contains_key(id) && unique(saved, id).is_some()
                && unique(visible, id) == Some(card)
                && let Some(before) = unique(confirmed, id).filter(|before| continuing(before, card))
            {
                if before != card {
                    self.1.insert(id.clone(), card.clone());
                }
                self.0.insert(id.clone(), Arc::new(()));
            }
        }
    }

    pub(in super::super) fn observe(&mut self, previous: &Saved, visible: &Saved) {
        self.0.retain(|id, _| {
            visible.cards.get(id).is_none()
                || unique(previous, id).zip(unique(visible, id)).is_some_and(|(before, now)| continuing(before, now))
        });
        self.forget_returned();
    }
}
