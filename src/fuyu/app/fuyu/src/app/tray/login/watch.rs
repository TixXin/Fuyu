use std::sync::{Arc, atomic::{AtomicBool, AtomicU64, Ordering}};

use app_shell_settings::{AtLogin, LoginItem};
use futures::channel::mpsc::UnboundedSender;

use super::{Event, LoginEvent, Report};

#[derive(Default)]
pub(super) struct Changes {
    stopped: AtomicBool,
    revision: AtomicU64,
}

impl Changes {
    pub(super) fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Ordering::Release);
    }

    pub(super) fn stopped(&self) -> bool {
        self.stopped.load(Ordering::Acquire)
    }
}

pub(super) struct Watched {
    pub item: Arc<dyn LoginItem>,
    pub changes: Arc<Changes>,
    pub events: UnboundedSender<Event>,
}

impl LoginItem for Watched {
    fn now(&self) -> Option<AtLogin> {
        if self.changes.stopped() {
            return None;
        }
        self.item.now()
    }

    fn set(&self, on: bool) -> Result<(), String> {
        if self.changes.stopped() {
            return Err(String::new());
        }
        let revision = self.changes.revision.fetch_add(1, Ordering::AcqRel) + 1;
        let result = self.item.set(on);
        drop(self.events.unbounded_send(Event::Autostart(LoginEvent(Report::Written(revision)))));
        result
    }

    fn open_settings(&self) -> bool {
        if self.changes.stopped() {
            return false;
        }
        self.item.open_settings()
    }
}
