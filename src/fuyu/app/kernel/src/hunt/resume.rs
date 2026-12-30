use std::{
    collections::BTreeMap,
    path::Path,
    sync::{Arc, Weak, atomic::Ordering},
};

use tokio::{
    sync::mpsc::{UnboundedSender, WeakUnboundedSender},
    task::JoinHandle,
    time::timeout,
};

use super::Hunt;
use crate::{
    News, Package, Status, Which, Why, files,
    install::Gate,
    lock,
    paper::{Written, last},
    roster::{Entry, Roster},
    shared::{Book, Shared},
    unit::Msg,
};

#[cfg(test)]
mod tests;

type Receipt = JoinHandle<Result<Result<(), String>, String>>;

pub(super) fn restored(path: &Path, hunt: &Hunt) -> BTreeMap<String, Entry> {
    let roster = path.with_file_name("roster.json");
    let read = |path: &Path| Roster::parse(&files::read(path).ok()??);
    let Some(mut roster) = read(&roster).or_else(|| read(&last(&roster))) else {
        return BTreeMap::new();
    };
    hunt.paused.iter().filter_map(|id| roster.plugins.remove_entry(id)).collect()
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
    package: Weak<Package>,
    gate: Weak<Gate>,
    tx: WeakUnboundedSender<Msg>,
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
            package: Arc::downgrade(package),
            gate: Arc::downgrade(&unit.gate),
            tx: unit.tx.downgrade(),
        };
        self.hunting.pauses.insert(Arc::clone(id), Arc::new(pause));
    }

    pub(crate) fn follow_update(&mut self, id: &Arc<str>) {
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
            let held = book.hunting.pauses.remove(id);
            let restored = book.hunting.restored.remove(&**id);
            if held.is_some() || restored.is_some() {
                book.roster.paused.remove(&**id);
            }
        } else if matches!(why, Some(Why::Paused)) && book.roster.paused.insert(id.to_string()) {
            book.remember_pause(id);
        } else if why.is_none() {
            book.hunting.pauses.remove(id);
            book.hunting.restored.remove(&**id);
        }
    }

    fn can_resume(&self, book: &Book, pause: &Arc<Pause>) -> bool {
        let id = &*pause.id;
        !self.closing.load(Ordering::SeqCst)
            && book.roster.paused.contains(id)
            && !book.hunted(id)
            && book.hunting.pauses.get(id).is_some_and(|held| Arc::ptr_eq(held, pause))
            && book.roster.plugins.get(id).is_some_and(|entry| {
                entry == &pause.entry && !safe_paused(*lock(&self.started), entry)
            })
            && book.packages.get(id).is_some_and(|package| {
                pause.package.ptr_eq(&Arc::downgrade(package))
                    && package.manifest.id == id
                    && package.manifest.runtime == pause.entry.runtime
                    && package.manifest.version == pause.entry.version
                    && package.folder == self.packages().join(&pause.entry.folder)
            })
            && book.units.get(id).is_some_and(|unit| {
                pause.gate.ptr_eq(&Arc::downgrade(&unit.gate))
                    && pause.tx.upgrade().is_some_and(|tx| tx.same_channel(&unit.tx))
                    && matches!(*lock(&unit.status), Status::Off { why: Some(Why::Paused) } | Status::Broken { .. })
            })
    }

    pub(super) async fn resume_hunt_pause(self: &Arc<Self>, pause: &Arc<Pause>) -> Result<(), String> {
        let id = &pause.id;
        let Some(gate) = pause.gate.upgrade() else { return Ok(()) };
        let _one_at_a_time = timeout(self.limits.update_wait, gate.serial.lock()).await
            .map_err(|_| format!("{id} 仍在忙，请重试 / {id} is still busy, try again"))?;
        let Some(pause) = lock(&self.book).hunting.pauses.get(id).cloned() else { return Ok(()) };
        let pause = &pause;
        if !self.can_resume(&lock(&self.book), pause) {
            return Ok(());
        }
        let (shared, name) = (Arc::clone(self), Arc::clone(id));
        let mut receipt = self.runtime.spawn(async move { shared.ask_unit(&name, Msg::Released).await });
        match timeout(self.limits.ask, &mut receipt).await {
            Ok(done) => done.map_err(|error| error.to_string())???,
            Err(_) => {
                self.resume_when_released(pause, receipt);
                return Err(format!("{id} 的清理尚未完成 / Cleanup for {id} is still pending"));
            }
        }
        self.finish_resume(pause)
    }

    fn resume_when_released(self: &Arc<Self>, pause: &Arc<Pause>, receipt: Receipt) {
        let (shared, pause) = (Arc::clone(self), Arc::clone(pause));
        self.runtime.spawn(async move {
            if !matches!(receipt.await, Ok(Ok(Ok(())))) {
                return;
            }
            let _hunt = shared.hunting.lock().await;
            let Some(gate) = pause.gate.upgrade() else { return };
            let _current = gate.serial.lock().await;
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
            if book.hunted(id) || !pause.tx.upgrade().is_some_and(|owner| owner.same_channel(tx)) {
                return;
            }
            Arc::clone(pause)
        };
        let shared = Arc::clone(self);
        self.runtime.spawn(async move {
            let Some(gate) = pause.gate.upgrade() else { return };
            {
                let _current = gate.serial.lock().await;
                if !shared.can_resume(&lock(&shared.book), &pause) {
                    return;
                }
            }
            let _hunt = shared.hunting.lock().await;
            if let Err(error) = shared.resume_hunt_pause(&pause).await {
                shared.trouble(Some(&pause.id), error);
            }
            shared.tell(News::Plugins);
        });
    }
}
