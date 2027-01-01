use std::{collections::BTreeMap, sync::{Arc, Mutex, MutexGuard, PoisonError, Weak}};

use app_shell_core::desktop::{cards::Card, settings::Saved};

use super::{super::moves::continuing, unique};

type Entries = BTreeMap<String, (Arc<()>, Option<Card>)>;

#[derive(Default)]
pub(in super::super) struct Instances(Arc<Mutex<Entries>>, BTreeMap<String, Card>);

impl Drop for Instances {
    fn drop(&mut self) {
        self.entries().clear();
    }
}

impl Instances {
    fn entries(&self) -> MutexGuard<'_, Entries> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(in super::super) fn board(&self) -> Weak<Mutex<Entries>> {
        Arc::downgrade(&self.0)
    }

    pub(in super::super) fn publish(&self, snapshots: Option<(&Saved, &Saved)>) {
        if Arc::weak_count(&self.0) == 0 {
            return;
        }
        for (id, (_, published)) in self.entries().iter_mut() {
            *published = snapshots.and_then(|(confirmed, visible)| {
                unique(visible, id)?;
                unique(confirmed, id).cloned()
            });
        }
    }

    pub(in super::super) fn bind(&self, id: &str) -> Option<Weak<()>> {
        self.entries().get(id).map(|(instance, _)| Arc::downgrade(instance))
    }

    pub(super) fn returned(&self, id: &str) -> Option<&Card> {
        self.1.get(id)
    }

    fn forget_returned(&mut self) {
        let entries = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        self.1.retain(|id, _| entries.contains_key(id));
    }

    pub(in super::super) fn complete(&self, saved: &Saved) -> bool {
        let entries = self.entries();
        saved.cards.items.iter().all(|card| entries.contains_key(&card.id))
    }

    pub(super) fn retire_missing(&mut self, confirmed: &Saved, saved: &Saved) {
        self.entries().retain(|id, _| {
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
                self.entries().entry(card.id.clone()).or_default();
            }
        }
        self.1.clear();
    }

    pub(in super::super) fn receive(&mut self, confirmed: &Saved, visible: &Saved, saved: &Saved) {
        self.retire_missing(confirmed, saved);
        for card in &saved.cards.items {
            let id = &card.id;
            if self.bind(id).is_none() && unique(saved, id).is_some()
                && unique(visible, id) == Some(card)
                && let Some(before) = unique(confirmed, id).filter(|before| continuing(before, card))
            {
                if before != card {
                    self.1.insert(id.clone(), card.clone());
                }
                self.entries().insert(id.clone(), (Arc::new(()), None));
            }
        }
    }

    pub(in super::super) fn observe(&mut self, previous: &Saved, visible: &Saved) {
        self.entries().retain(|id, _| {
            visible.cards.get(id).is_none()
                || unique(previous, id).zip(unique(visible, id)).is_some_and(|(before, now)| continuing(before, now))
        });
        self.forget_returned();
    }
}
