use std::time::Instant;

use super::reader::{ChatReader, Flash, Listing, PlainReason};
use super::source::ReminderSignal;

pub(super) type Look = Box<dyn FnMut() -> Listing>;

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Running {
    pub(super) process_id: u32,
    pub(super) account: String,
}

struct Instance {
    process_id: u32,
    account: String,
    reader: ChatReader<Look>,
}

pub(super) struct Instances<M: FnMut(u32) -> Look> {
    make: M,
    list: Vec<Instance>,
    allowed: bool,
    orphan: bool,
}

impl<M: FnMut(u32) -> Look> Instances<M> {
    pub(super) fn new(make: M, allowed: bool) -> Self {
        Self {
            make,
            list: Vec::new(),
            allowed,
            orphan: false,
        }
    }

    pub(super) fn sync(&mut self, running: &[Running]) -> bool {
        let before: Vec<(u32, String)> = self.running();
        let mut kept: Vec<Instance> = Vec::with_capacity(running.len());
        for entry in running {
            let instance = match self
                .list
                .iter()
                .position(|instance| instance.process_id == entry.process_id)
            {
                Some(index) => self.list.swap_remove(index),
                None => Instance {
                    process_id: entry.process_id,
                    account: String::new(),
                    reader: ChatReader::new((self.make)(entry.process_id), self.allowed),
                },
            };
            kept.push(Instance {
                account: entry.account.clone(),
                ..instance
            });
        }
        self.list = kept;
        self.running() != before
    }

    fn running(&self) -> Vec<(u32, String)> {
        self.list
            .iter()
            .map(|instance| (instance.process_id, instance.account.clone()))
            .collect()
    }

    pub(super) fn knows(&self, process_id: u32) -> bool {
        self.list
            .iter()
            .any(|instance| instance.process_id == process_id)
    }

    pub(super) fn set_allowed(&mut self, allowed: bool) {
        self.allowed = allowed;
        for instance in &mut self.list {
            instance.reader.set_allowed(allowed);
        }
    }

    pub(super) fn rebaseline(&mut self, process_id: u32) {
        for instance in &mut self.list {
            if instance.process_id == process_id {
                instance.reader.rebaseline();
            }
        }
    }

    pub(super) fn signal(
        &mut self,
        signal: ReminderSignal,
        process_id: u32,
        now: Instant,
    ) -> Option<String> {
        let known = self.knows(process_id);
        if signal == ReminderSignal::Attention && self.list.is_empty() {
            self.orphan = true;
        }
        let mut account = None;
        for instance in &mut self.list {
            let target = !known || instance.process_id == process_id;
            match signal {
                ReminderSignal::Attention if target => instance.reader.flashed(now),
                ReminderSignal::ActivatedElsewhere => instance.reader.activated(false, now),
                ReminderSignal::Activated => {
                    instance.reader.activated(target, now);
                    if known && target {
                        account = Some(instance.account.clone());
                    }
                }
                _ => {}
            }
        }
        account
    }

    pub(super) fn tick(&mut self, now: Instant) -> Vec<(Option<String>, Flash)> {
        let mut out: Vec<(Option<String>, Flash)> = Vec::new();
        if std::mem::take(&mut self.orphan) {
            let reason = self.allowed.then_some(PlainReason::Unreadable);
            out.push((None, Flash::Plain(reason)));
        }
        out.extend(self.list.iter_mut().filter_map(|instance| {
            instance
                .reader
                .tick(now)
                .map(|flash| (Some(instance.account.clone()), flash))
        }));
        out
    }
}
