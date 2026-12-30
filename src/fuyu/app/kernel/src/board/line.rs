use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Closed, Inbound, Point, Surface};
use serde_json::value::RawValue;
use tokio::sync::mpsc::WeakUnboundedSender;

use super::Board;
use crate::{Kernel, copy::Run, lock, shared::Shared, unit::Msg};

pub(crate) struct LinePublisher {
    pub run: Weak<Run>,
    pub tx: WeakUnboundedSender<Msg>,
}

pub(crate) struct LineExpiry {
    key: (Arc<str>, Surface),
    revision: u64,
    run: Weak<Run>,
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
        self.store(plugin, surface, content, run, by_user, (Weak::new(), publisher))
    }

    fn take_publisher(&self, key: &(Arc<str>, Surface), revision: u64) -> Option<Box<LinePublisher>> {
        let mut table = lock(&self.0);
        let item = table.all.get_mut(key)?;
        if item.revision != revision {
            return None;
        }
        item.line.take()
    }
}

impl LineExpiry {
    pub fn active(&self, shared: &Shared) -> Option<Arc<Run>> {
        let launched = lock(&shared.launched);
        let active = launched.get(&self.key.0)?;
        (self.run.ptr_eq(&Arc::downgrade(active)) && !active.stopping.load(Ordering::SeqCst))
            .then(|| Arc::clone(active))
    }

    pub fn current(&self, board: &Board, plugin: &Arc<str>, run: u64) -> bool {
        &self.key.0 == plugin && lock(&board.0).all.get(&self.key)
            .is_some_and(|item| item.revision == self.revision && item.run == run)
    }

    pub fn message(&self) -> Inbound {
        Inbound::Closed { surface: self.key.1.clone(), why: Closed::Expired }
    }
}

impl Kernel {
    pub fn close_line(&self, plugin: &str, surface: Surface, revision: u64, why: Closed) -> bool {
        if surface.point != Point::Line || why != Closed::Expired || self.0.closing.load(Ordering::SeqCst) {
            return false;
        }
        let key = (Arc::from(plugin), surface);
        let Some(publisher) = self.0.board.take_publisher(&key, revision) else { return false };
        let expiry = LineExpiry { key, revision, run: publisher.run };
        if expiry.active(&self.0).is_none() {
            return false;
        }
        publisher.tx.upgrade().is_some_and(|tx| tx.send(Msg::LineExpired(expiry)).is_ok())
    }
}
