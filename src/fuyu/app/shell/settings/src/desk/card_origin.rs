use std::{collections::BTreeMap, sync::{Arc, Mutex, Weak}};

use app_kernel::{Kernel, PluginRecord, PluginState, PluginStates, Status};
use app_shell_core::desktop::{cards::Card, settings::Saved};

use crate::{Desk, Source};

type Board = Mutex<BTreeMap<String, (Arc<()>, Option<Card>)>>;
type Snapshot = BTreeMap<String, (Weak<()>, Card)>;

#[derive(Default)]
pub(super) struct Registration(Mutex<Weak<Board>>);

impl Registration {
    pub(super) fn clear(&self) {
        if let Ok(mut board) = self.0.lock() {
            *board = Weak::new();
        }
    }

    fn snapshot(&self) -> Option<(Weak<Board>, Snapshot)> {
        let board = self.0.lock().ok()?.clone();
        let entries = board.upgrade()?.lock().ok()?.iter().filter_map(|(id, (instance, card))| {
            Some((id.clone(), (Arc::downgrade(instance), card.clone()?)))
        }).collect();
        Some((board, entries))
    }
}

#[derive(Clone)]
pub struct CardOrigin {
    board: Weak<Board>,
    kernel: Weak<Kernel>,
    instance: Weak<()>,
    card: Card,
    owners: PluginStates,
}

impl CardOrigin {
    pub fn matches_provider(&self, card: &Card, provider: Option<&PluginState>) -> bool {
        self.card == *card && match (self.owners.get(&card.plugin), provider) {
            (Some(PluginRecord::Installed(first)), Some(other)) => {
                first.same_package(other) == Some(true) && first.runtime == other.runtime
                    && first.version == other.version && first.since == other.since
                    && !other.update_pending && !matches!(other.status, None | Some(Status::Updating))
            }
            (None, None) => true,
            _ => false,
        }
    }

    pub(super) fn owners(&self) -> &PluginStates {
        &self.owners
    }

    pub(super) fn card(&self) -> &Card {
        &self.card
    }

    pub(super) fn valid(&self, desk: &Desk, kernel: &Arc<Kernel>) -> bool {
        let Ok(current) = desk.kernel.lock() else { return false };
        if !self.kernel.ptr_eq(&Arc::downgrade(kernel))
            || !current.as_ref().is_some_and(|current| Arc::ptr_eq(current, kernel))
        {
            return false;
        }
        let Ok(active) = desk.desktop_instances.0.lock() else { return false };
        if !self.board.ptr_eq(&active) { return false }
        let Some(board) = active.upgrade() else { return false };
        let Ok(entries) = board.lock() else { return false };
        let Some((instance, Some(card))) = entries.get(&self.card.id) else { return false };
        card.plugin == self.card.plugin && card.widget == self.card.widget
            && self.instance.ptr_eq(&Arc::downgrade(instance))
    }
}

impl Desk {
    pub fn register_desktop_instances(self: &Arc<Self>, board: Weak<Board>) {
        if let Ok(mut active) = self.desktop_instances.0.lock() {
            *active = board;
        }
    }

    pub fn desktop_with_origins(&self) -> (Saved, Option<String>, BTreeMap<String, CardOrigin>) {
        let start = self.desktop_instances.snapshot();
        let mut origins = BTreeMap::new();
        let Some(saved) = self.numbered_desktop() else {
            let (saved, trouble) = self.desktop();
            return (saved, trouble, origins);
        };
        let (Some((board, entries)), Some(kernel)) = (start, self.plugin_kernel()) else {
            return (saved, None, origins);
        };
        let owners = kernel.plugin_states();
        let Some(active) = board.upgrade() else { return (saved, None, origins) };
        let Ok(mut latest) = active.lock() else { return (saved, None, origins) };
        for (id, (instance, confirmed)) in entries {
            let Some((live, Some(now))) = latest.get(&id) else { continue };
            if !instance.ptr_eq(&Arc::downgrade(live)) || now != &confirmed {
                continue;
            }
            let Some(card) = saved.cards.get(&id).filter(|card| Self::continues(&confirmed, card)) else {
                latest.remove(&id);
                continue;
            };
            if *card != confirmed { continue }
            let expected = match owners.get(&card.plugin) {
                Some(PluginRecord::Installed(owner)) if owner.readable() && !owner.update_pending
                    && owner.version.is_some() && !matches!(owner.status, None | Some(Status::Updating)) => {
                    [(card.plugin.clone(), PluginRecord::Installed(owner.clone()))].into()
                }
                None => PluginStates::new(),
                _ => continue,
            };
            let origin = CardOrigin {
                board: board.clone(),
                kernel: Arc::downgrade(&kernel),
                instance,
                card: confirmed,
                owners: expected,
            };
            origins.insert(id, origin);
        }
        drop(latest);
        origins.retain(|_, origin| origin.valid(self, &kernel));
        (saved, None, origins)
    }
}
