use std::sync::{Arc, Mutex, atomic::Ordering};

use super::{SwitchSnapshot, SwitchStart};
use crate::{
    News, Package, Status, Why, lock,
    shared::{Book, Shared, UnitHandle},
    unit::Msg,
};

#[derive(Default)]
pub(crate) struct Incident(Mutex<Option<Stamp>>);

#[derive(Clone, Default)]
pub(super) struct Stamp(Arc<()>);

impl PartialEq for Stamp {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Incident {
    pub(super) fn stamp(&self) -> Stamp {
        lock(&self.0).get_or_insert_default().clone()
    }

    pub(super) fn end(&self) -> bool {
        lock(&self.0).take().is_some()
    }
}

impl Stamp {
    pub(super) fn current(&self, unit: &UnitHandle) -> bool {
        lock(&unit.gate.incident.0).as_ref() == Some(self)
    }
}

impl Shared {
    pub(crate) fn publish_status(
        &self,
        id: &str,
        status: &Arc<Mutex<Status>>,
        next: &Status,
        suspended: bool,
    ) -> bool {
        let mut book = lock(&self.book);
        if suspended
            && book.roster.missing_runtime.contains(id)
            && matches!(next, Status::Broken { why } if why != Status::NODE_UNAVAILABLE)
        {
            book.roster.suspended.insert(id.to_owned());
        } else {
            book.roster.suspended.remove(id);
        }
        let mut now = lock(status);
        let changed = *now != *next;
        let released = matches!(*now, Status::Broken { .. })
            && matches!(next, Status::Off { why: None | Some(Why::Faults { .. }) });
        let expired = !released
            && (changed || matches!(next, Status::Broken { .. }))
            && book.units.get(id).is_some_and(|unit| {
                Arc::ptr_eq(status, &unit.status) && unit.gate.incident.end()
            });
        now.clone_from(next);
        changed || expired
    }
}

pub(super) struct RetryWake {
    pub package: Arc<Package>,
    pub saved: SwitchSnapshot,
}

impl RetryWake {
    fn current(&self, shared: &Shared, book: &Book, blocked: bool) -> Option<UnitHandle> {
        let unit = self.saved.target(shared, book).ok()?;
        if shared.closing.load(Ordering::SeqCst)
            || book.roster.missing_runtime.contains(self.saved.id()) != blocked
            || !self.saved.same_incident(&unit)
            || !matches!(*lock(&unit.status), Status::Broken { .. } | Status::Off { .. })
        {
            return None;
        }
        Some(unit)
    }

    pub(super) fn wake(self, shared: &Shared) -> SwitchStart {
        let id = &self.package.id;
        let missing = self.package.code.is_some() && !shared.runner.available(self.package.manifest.runtime);
        let needed = !missing && shared.is_needed(&self.package);
        let mut book = lock(&shared.book);
        let Some(unit) = self.current(shared, &book, self.saved.runtime_blocked()) else {
            return SwitchStart::Unavailable;
        };
        let start = if missing {
            book.roster.suspended.remove(&**id);
            if book.roster.missing_runtime.insert(id.to_string()) {
                unit.gate.incident.end();
            }
            let status = Status::Broken { why: Status::NODE_UNAVAILABLE.into() };
            lock(&unit.status).clone_from(&status);
            drop(book);
            shared.tell(News::Status { plugin: Arc::clone(id), status });
            SwitchStart::RuntimeBlocked
        } else {
            book.roster.missing_runtime.remove(&**id);
            book.roster.suspended.remove(&**id);
            if needed {
                drop(book);
                shared.listen_ahead();
                let book = lock(&shared.book);
                let Some(unit) = self.current(shared, &book, false) else {
                    return SwitchStart::Unavailable;
                };
                unit.gate.incident.end();
                let on = Msg::On { package: self.package, start: true };
                if unit.tx.send(on).is_err() {
                    return SwitchStart::Unavailable;
                }
                SwitchStart::Requested
            } else {
                unit.gate.incident.end();
                *lock(&unit.status) = Status::NotNeeded;
                drop(book);
                SwitchStart::NotNeeded
            }
        };
        shared.holder_changed();
        start
    }
}
