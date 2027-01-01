use std::{collections::BTreeMap, sync::{Arc, Weak, atomic::Ordering}};

use fuyu_api::{Closed, Inbound, Point, Surface};
use serde_json::value::RawValue;
use tokio::sync::mpsc::WeakUnboundedSender;

use super::{Board, Publisher, Stored};
use crate::{BATCH_LIMIT, Kernel, News, copy::Run, lock, shared::Shared, unit::Msg};

mod accept;
pub(crate) use accept::LineAcceptance;

#[cfg(test)]
mod tests;

const MAX_PENDING: usize = 1024;
const MAX_KEY_BYTES: usize = 2 * BATCH_LIMIT;

#[derive(Default)]
pub(super) struct LineState {
    pending: Vec<Pending>,
    updates: BTreeMap<Arc<str>, DeferredRefresh>,
}

struct Pending {
    origin: Arc<Origin>,
    keys: BTreeMap<Arc<Surface>, u64>,
    messages: usize,
    bytes: usize,
}

struct DeferredRefresh {
    through_revision: u64,
    removed: Vec<Surface>,
}

pub(crate) struct LinePublisher {
    pub run: Weak<Run>,
    pub tx: WeakUnboundedSender<Msg>,
}

struct Origin {
    shared: Weak<Shared>,
    plugin: Arc<str>,
    run: Weak<Run>,
}

pub(crate) struct LineExpiry {
    origin: Arc<Origin>,
    surface: Arc<Surface>,
    revision: u64,
    run_number: u64,
}

fn key_bytes(surface: &Surface) -> usize {
    surface.id.len() + surface.instance.as_ref().map_or(0, String::len)
}

impl LineState {
    pub(super) fn revoke(&mut self, plugin: &Arc<str>, surface: &Surface) {
        if surface.point == Point::Line {
            for pending in self.pending.iter_mut().filter(|group| &group.origin.plugin == plugin) {
                pending.keys.remove(surface);
            }
        }
    }

    pub(super) fn published(&mut self, plugin: &Arc<str>, surface: &Surface) {
        if surface.point != Point::Line {
            return;
        }
        self.revoke(plugin, surface);
        if let Some(update) = self.updates.get_mut(plugin) {
            update.removed.retain(|old| old != surface);
        }
    }

    fn reserve(
        &mut self, shared: &Arc<Shared>, (plugin, surface): (Arc<str>, Surface), item: &mut Stored,
    ) -> Option<(LineExpiry, WeakUnboundedSender<Msg>)> {
        let LinePublisher { run, tx } = *item.line.take()?;
        let bytes = key_bytes(&surface);
        if bytes > MAX_KEY_BYTES || run.strong_count() == 0 {
            return None;
        }
        let existing = self.pending.iter_mut().find(|group| {
            group.origin.plugin == plugin && group.origin.run.ptr_eq(&run)
        });
        let pending = match existing {
            Some(group) => group,
            None => {
                let origin = Arc::new(Origin { shared: Arc::downgrade(shared), plugin, run });
                self.pending.push(Pending {
                    origin, keys: BTreeMap::new(), messages: 0, bytes: 0,
                });
                self.pending.last_mut().unwrap()
            }
        };
        if pending.messages >= MAX_PENDING || bytes > MAX_KEY_BYTES - pending.bytes {
            return None;
        }
        let surface = Arc::new(surface);
        pending.keys.insert(surface.clone(), item.revision);
        pending.messages += 1;
        pending.bytes += bytes;
        let expiry = LineExpiry {
            origin: pending.origin.clone(), surface, revision: item.revision, run_number: item.run,
        };
        Some((expiry, tx))
    }
}

impl Drop for LineExpiry {
    fn drop(&mut self) {
        let Some(shared) = self.origin.shared.upgrade() else { return };
        let mut table = lock(&shared.board.0);
        let pending = &mut table.lines.pending;
        let Some(index) = pending.iter().position(|group| Arc::ptr_eq(&group.origin, &self.origin)) else { return };
        let group = &mut pending[index];
        if group.keys.get(&self.surface) == Some(&self.revision) {
            group.keys.remove(&self.surface);
        }
        group.messages -= 1;
        group.bytes -= key_bytes(&self.surface);
        if group.messages == 0 {
            pending.swap_remove(index);
        }
    }
}

impl Board {
    pub fn put_line(
        &self,
        plugin: &Arc<str>,
        surface: &Surface,
        content: Arc<RawValue>,
        run: u64,
        by_user: bool,
        publisher: Option<Box<LinePublisher>>,
    ) -> Result<Option<u64>, (u64, String)> {
        self.store(plugin, surface, content, run, by_user, Publisher { line: publisher, ..Default::default() })
    }

    pub(crate) fn end_line_run(&self, run: &Arc<Run>) {
        let owner = Arc::downgrade(run);
        lock(&self.0).lines.pending.retain(|group| !group.origin.run.ptr_eq(&owner));
    }

    pub(crate) fn defer_line_refresh(&self, plugin: &Arc<str>) {
        let mut table = lock(&self.0);
        if !table.all.keys().any(|(owner, surface)| owner == plugin && surface.point == Point::Line) {
            return;
        }
        let through_revision = table.revision;
        table.lines.updates.entry(plugin.clone()).or_insert_with(|| DeferredRefresh {
            through_revision, removed: Vec::new(),
        });
    }

    pub(crate) fn finish_line_refresh(&self, plugin: &Arc<str>) -> Vec<Surface> {
        lock(&self.0).lines.updates.remove(plugin).map_or_else(Vec::new, |update| update.removed)
    }
}

impl LineExpiry {
    fn send(self, shared: &Shared, tx: WeakUnboundedSender<Msg>) -> bool {
        if self.active(shared).is_none() {
            return false;
        }
        tx.upgrade().is_some_and(|tx| tx.send(Msg::LineExpired(self)).is_ok())
    }

    pub fn active(&self, shared: &Shared) -> Option<Arc<Run>> {
        let launched = lock(&shared.launched);
        let active = launched.get(&self.origin.plugin)?;
        (self.origin.run.ptr_eq(&Arc::downgrade(active)) && !active.stopping.load(Ordering::SeqCst))
            .then(|| Arc::clone(active))
    }

    pub fn current(&self, board: &Board, plugin: &Arc<str>, run: u64) -> bool {
        if &self.origin.plugin != plugin || self.run_number != run {
            return false;
        }
        lock(&board.0).lines.pending.iter()
            .find(|group| Arc::ptr_eq(&group.origin, &self.origin))
            .and_then(|pending| pending.keys.get(&self.surface))
            == Some(&self.revision)
    }

    pub fn message(&self) -> Inbound {
        Inbound::Closed { surface: (*self.surface).clone(), why: Closed::Expired }
    }
}

impl Kernel {
    pub fn close_line(&self, plugin: &str, surface: Surface, revision: u64, why: Closed) -> bool {
        if surface.point != Point::Line || why != Closed::Expired || self.0.closing.load(Ordering::SeqCst) {
            return false;
        }
        let key = (Arc::from(plugin), surface);
        let mut table = lock(&self.0.board.0);
        if table.all.get(&key).is_none_or(|item| item.revision != revision) {
            return false;
        }
        let (stored_key, mut item) = table.all.remove_entry(&key).unwrap();
        let refresh = if let Some(update) = table.lines.updates.get_mut(&key.0)
            && revision <= update.through_revision
        {
            update.removed.push(key.1);
            None
        } else {
            Some(News::Placed { plugin: key.0, surface: key.1 })
        };
        let delivery = table.lines.reserve(&self.0, stored_key, &mut item);
        drop(table);
        drop(item);
        if let Some(news) = refresh {
            self.0.tell(news);
        }
        delivery.is_some_and(|(expiry, tx)| expiry.send(&self.0, tx))
    }
}
