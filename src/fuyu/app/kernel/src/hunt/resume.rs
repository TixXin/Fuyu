use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Weak, atomic::{AtomicBool, Ordering}},
};

use tokio::{
    sync::{mpsc::UnboundedSender, oneshot},
    time::timeout,
};

use super::{Hunt, owner::{Identity, Owner}};
use crate::{
    News, Status, Which, Why, files,
    lock,
    paper::{Written, last},
    roster::{Entry, Roster},
    shared::{Book, Shared},
    unit::Msg,
};

mod pending;

#[cfg(test)]
mod tests;

type Receipt = oneshot::Receiver<Result<(), String>>;

pub(super) fn restored(path: &Path, hunt: &Hunt) -> (BTreeMap<String, Entry>, BTreeMap<String, Owner>) {
    let roster = path.with_file_name("roster.json");
    let read = |path: &Path| Roster::parse(&files::read(path).ok()??);
    let Some(mut roster) = read(&roster).or_else(|| read(&last(&roster))) else {
        return Default::default();
    };
    let pauses = hunt.paused.iter().filter_map(|id| {
        Some((id.clone(), roster.plugins.get(id)?.clone()))
    }).collect();
    let owners = hunt.suspects.iter().map(|id| {
        let (id, entry) = roster.plugins.remove_entry(id)?;
        Some((id, Owner::saved(entry)))
    }).collect::<Option<_>>().unwrap_or_default();
    (pauses, owners)
}

pub(super) fn safe_paused(which: Which, entry: &Entry) -> bool {
    entry.off.is_none()
        && match which {
            Which::All => false,
            Which::Official | Which::OfficialBefore => !entry.official,
            Which::Nothing => true,
        }
}

pub(super) struct Pause {
    id: Arc<str>,
    entry: Entry,
    live: Identity,
    waiting: AtomicBool,
}

impl Book {
    fn hunted(&self, id: &str) -> bool {
        self.hunting.now().is_some_and(|hunt| hunt.paused.iter().any(|name| name == id))
    }

    fn remember_pause(&mut self, id: &Arc<str>) {
        let Some(entry) = self.roster.plugins.get(&**id) else { return };
        let Some(package) = self.packages.get(id) else { return };
        let Some(unit) = self.units.get(id) else { return };
        if entry.off.is_some() || entry.updating.is_some() {
            return;
        }
        let pause = Pause {
            id: Arc::clone(id),
            entry: entry.clone(),
            live: Identity::capture(package, unit),
            waiting: AtomicBool::new(false),
        };
        self.hunting.pauses.insert(Arc::clone(id), Arc::new(pause));
    }

    pub(crate) fn follow_update(&mut self, id: &Arc<str>) {
        self.invalidate_hunt(id);
        if let Some(entry) = self.roster.plugins.get(&**id)
            && let Some(restored) = self.hunting.restored.get_mut(&**id)
        {
            restored.clone_from(entry);
        }
        if self.hunting.pauses.contains_key(id) {
            self.remember_pause(id);
        }
    }

    pub(super) fn prepare_resumes(&mut self) {
        for (id, entry) in std::mem::take(&mut self.hunting.restored) {
            if !self.units.contains_key(id.as_str()) {
                self.roster.paused.remove(&id);
            } else if self.roster.paused.contains(&id)
                && self.roster.plugins.get(&id) == Some(&entry)
                && self.units.get(id.as_str()).is_some_and(|unit| {
                    matches!(*lock(&unit.status), Status::Off { why: Some(Why::Paused) })
                })
            {
                self.remember_pause(&id.into());
            }
        }
        self.roster.paused.retain(|id| self.roster.plugins.contains_key(id));
        self.hunting.pauses.retain(|id, _| self.roster.paused.contains(&**id));
    }
}

impl Shared {
    pub(crate) fn record_hunt_stop(&self, id: &Arc<str>, tx: &UnboundedSender<Msg>, why: Option<&Why>) {
        let mut book = lock(&self.book);
        if !book.units.get(id).is_some_and(|unit| unit.tx.same_channel(tx)) {
            return;
        }
        if book.roster.plugins.get(&**id).is_none_or(|entry| entry.off.is_some()) {
            book.invalidate_hunt(id);
            let held = book.hunting.pauses.remove(id);
            let restored = book.hunting.restored.remove(&**id);
            if held.is_some() || restored.is_some() {
                book.roster.paused.remove(&**id);
            }
        } else if matches!(why, Some(Why::Paused)) && book.roster.paused.insert(id.to_string()) {
            book.remember_pause(id);
        } else if why.is_none() {
            book.invalidate_hunt(id);
            book.hunting.pauses.remove(id);
            book.hunting.restored.remove(&**id);
        }
    }

    fn can_resume(&self, book: &Book, pause: &Arc<Pause>) -> bool {
        self.resume_candidate(book, pause, false)
    }

    fn resume_candidate(&self, book: &Book, pause: &Arc<Pause>, allow_update: bool) -> bool {
        let id = &*pause.id;
        !self.closing.load(Ordering::SeqCst)
            && book.roster.paused.contains(id)
            && !book.hunted(id)
            && book.hunting.pauses.get(id).is_some_and(|held| Arc::ptr_eq(held, pause))
            && book.roster.plugins.get(id).is_some_and(|entry| {
                if safe_paused(*lock(&self.started), entry) {
                    return false;
                }
                if allow_update && entry.updating.is_some() {
                    let mut original = entry.clone();
                    original.updating = None;
                    original == pause.entry
                } else {
                    entry == &pause.entry
                }
            })
            && pause.live.matches(self, book, id, &pause.entry)
            && book.units.get(id).is_some_and(|unit| {
                matches!(*lock(&unit.status), Status::Off { why: Some(Why::Paused) } | Status::Broken { .. })
            })
    }

    pub(super) async fn resume_hunt_pause(self: &Arc<Self>, pause: &Arc<Pause>) -> Result<(), String> {
        let id = &pause.id;
        let Some(gate) = pause.live.gate.upgrade() else { return Ok(()) };
        let busy = || format!("{id} 仍在忙，请重试 / {id} is still busy, try again");
        let updating = lock(&self.book).roster.plugins.get(&**id).is_some_and(|entry| entry.updating.is_some());
        if updating {
            return if self.queue_resume(pause) { Err(busy()) } else { Ok(()) };
        }
        let Ok(_one_at_a_time) = timeout(self.limits.update_wait, gate.serial.lock()).await else {
            self.queue_resume(pause);
            return Err(busy());
        };
        Self::resume_locked(Arc::downgrade(self), pause).await
    }

    async fn resume_locked(shared: Weak<Self>, pause: &Arc<Pause>) -> Result<(), String> {
        let id = &pause.id;
        let (done, mut receipt) = oneshot::channel();
        let ask = {
            let Some(shared) = shared.upgrade() else { return Ok(()) };
            let book = lock(&shared.book);
            if !shared.can_resume(&book, pause) {
                return Ok(());
            }
            book.units[id].tx.send(Msg::Released(done)).map_err(|_| format!("{id} is not installed"))?;
            shared.limits.ask
        };
        let result = timeout(ask, &mut receipt).await;
        let Some(shared) = shared.upgrade() else { return Ok(()) };
        match result {
            Ok(done) => done.map_err(|_| "Fuyu is closing")??,
            Err(_) => {
                shared.resume_when_released(pause, receipt);
                return Err(format!("{id} 的清理尚未完成 / Cleanup for {id} is still pending"));
            }
        }
        shared.finish_resume(pause)
    }

    fn resume_when_released(self: &Arc<Self>, pause: &Arc<Pause>, receipt: Receipt) {
        let (shared, pause) = (Arc::downgrade(self), Arc::downgrade(pause));
        self.runtime.spawn(async move {
            if !matches!(receipt.await, Ok(Ok(()))) {
                return;
            }
            let Some(pause) = pause.upgrade() else { return };
            let Some(gate) = pause.live.gate.upgrade() else { return };
            let _current = gate.serial.lock().await;
            let Some(shared) = shared.upgrade() else { return };
            if let Err(error) = shared.finish_resume(&pause) {
                shared.trouble(Some(&pause.id), error);
            }
            shared.tell(News::Plugins);
        });
    }

    fn finish_resume(&self, pause: &Arc<Pause>) -> Result<(), String> {
        let id = &pause.id;
        {
            let mut book = lock(&self.book);
            if !self.can_resume(&book, pause) {
                return Ok(());
            }
            let unit = &book.units[id];
            if unit.tx.is_closed() || !matches!(*lock(&unit.status), Status::Off { why: Some(Why::Paused) }) {
                return Err(format!("还不能恢复 {id} / Cannot resume {id} yet"));
            }
            book.hunting.pauses.remove(id);
            book.roster.paused.remove(&**id);
        }
        self.wake(id);
        Ok(())
    }

    pub(crate) fn hunt_released(self: &Arc<Self>, id: &Arc<str>, tx: &UnboundedSender<Msg>) {
        let pause = {
            let book = lock(&self.book);
            let Some(pause) = book.hunting.pauses.get(id) else { return };
            if book.hunted(id) || !pause.live.tx.upgrade().is_some_and(|owner| owner.same_channel(tx)) {
                return;
            }
            Arc::clone(pause)
        };
        self.queue_resume(&pause);
    }
}
