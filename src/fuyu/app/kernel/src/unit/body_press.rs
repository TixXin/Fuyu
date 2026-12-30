use std::sync::{Arc, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct};
use tokio::{sync::mpsc::{self, WeakUnboundedSender}, time::Instant};

use super::{ActOrigin, Msg, Phase, Queued, Status, Unit};
use crate::{
    Kernel, Placed, board::BodyCard, cause::Cause, lock,
    shared::{Book, Shared, UnitHandle},
};

#[cfg(test)]
mod tests;

struct Source {
    card: BodyCard,
    channel: WeakUnboundedSender<Msg>,
    since: u64,
}

pub(crate) struct BodyPress {
    source: Arc<Source>,
    pressed: Instant,
    seal: String,
}

enum Busy {
    Locked,
    Refused,
}

pub(super) enum Press {
    Other(String),
    Body(BodyPress),
}

impl Source {
    fn target<'a>(&self, shared: &Shared, book: &'a Book) -> Option<&'a UnitHandle> {
        let id = self.card.plugin();
        let package = book.packages.get(id)?;
        let unit = book.units.get(id)?;
        let entry = book.roster.plugins.get(id)?;
        if shared.closing.load(Ordering::SeqCst) || !book.roster.on(id) || entry.updating.is_some()
            || !self.card.belongs_to(package) || package.code.is_none() || package.manifest.id != id
            || entry.since != self.since || package.manifest.version != entry.version
            || package.manifest.runtime != entry.runtime || package.folder != shared.packages().join(&entry.folder)
            || unit.tx.is_closed() || !unit.tx.same_channel(&self.channel.upgrade()?)
        {
            return None;
        }
        Some(unit)
    }

    fn send(self: &Arc<Self>, shared: &Arc<Shared>, act: UserAct, seal: String, pressed: Instant) -> bool {
        if act.action.is_empty() {
            return false;
        }
        let waits = seal.is_empty();
        let press = BodyPress { source: self.clone(), pressed, seal };
        match self.sender(shared, false) {
            Err(Busy::Locked) if waits => {
                let (source, shared) = (self.clone(), shared.clone());
                shared.runtime.clone().spawn(async move {
                    if let Ok(tx) = source.sender(&shared, true) {
                        let _ = tx.send(Msg::BodyPress(press, act));
                    }
                });
                true
            }
            sender => sender.is_ok_and(|tx| tx.send(Msg::BodyPress(press, act)).is_ok()),
        }
    }

    fn sender(&self, shared: &Shared, wait: bool) -> Result<mpsc::UnboundedSender<Msg>, Busy> {
        let book = if wait { lock(&shared.book) } else { shared.book.try_lock().map_err(|_| Busy::Locked)? };
        let unit = self.target(shared, &book).ok_or(Busy::Refused)?;
        let status = if wait { lock(&unit.status) } else { unit.status.try_lock().map_err(|_| Busy::Locked)? };
        if !matches!(*status, Status::Idle | Status::Starting | Status::Running) {
            return Err(Busy::Refused);
        }
        let bodies = if wait { shared.board.bodies() } else { shared.board.try_bodies().ok_or(Busy::Locked)? };
        if !bodies.contains(&self.card) {
            return Err(Busy::Refused);
        }
        Ok(unit.tx.clone())
    }

    fn registered(&self, unit: &Unit, book: &Book) -> bool {
        self.card.plugin() == unit.id.as_ref()
            && unit.package.as_ref().is_some_and(|package| self.card.belongs_to(package))
            && self.target(&unit.shared, book).is_some_and(|current| {
                current.tx.same_channel(&unit.tx) && Arc::ptr_eq(&current.status, &unit.status)
            })
    }
}

impl Kernel {
    pub fn bind_banner_body(
        &self, placed: &Placed,
    ) -> Option<impl Fn(UserAct, String, Instant) -> bool + Send + Sync + use<>> {
        let book = lock(&self.0.book);
        let card = self.0.board.body_card(placed)?;
        let source = Arc::new(Source {
            channel: book.units.get(card.plugin())?.tx.downgrade(),
            since: book.roster.plugins.get(card.plugin())?.since,
            card,
        });
        source.target(&self.0, &book)?;
        let shared = Arc::downgrade(&self.0);
        Some(move |act, seal, pressed| {
            shared.upgrade().is_some_and(|shared| source.send(&shared, act, seal, pressed))
        })
    }
}

impl Unit {
    pub(super) fn user(
        &mut self, surface: Surface, act: UserAct, seal: String, origin: Option<ActOrigin>,
    ) -> bool {
        self.queue_user(surface, act, Press::Other(seal), origin)
    }

    fn queue_user(&mut self, surface: Surface, act: UserAct, press: Press, origin: Option<ActOrigin>) -> bool {
        if matches!(self.phase, Phase::Off) || self.queue.len() >= self.shared.limits.queued {
            return false;
        }
        self.queue.push_back(Queued::User(surface, act, press, origin));
        true
    }

    pub(super) fn enqueue_body(&mut self, press: BodyPress, act: UserAct) {
        let shared = self.shared.clone();
        let book = lock(&shared.book);
        if !self.taking_answers() || !press.source.registered(self, &book) {
            return;
        }
        let bodies = shared.board.bodies();
        let card = &press.source.card;
        if bodies.contains(card) {
            self.queue_user(card.surface().clone(), act, Press::Body(press), None);
        }
    }

    pub(super) fn owns_body(&self, surface: &Surface, press: &BodyPress) -> bool {
        let book = lock(&self.shared.book);
        self.taking_answers() && surface == press.source.card.surface()
            && press.source.registered(self, &book)
            && self.shared.board.bodies().contains(&press.source.card)
    }

    pub(super) fn commit_bodies(&mut self, texts: &mut [String], pending: Vec<(usize, u64, BodyPress)>) -> bool {
        if pending.is_empty() { return false; }
        let shared = self.shared.clone();
        let book = lock(&shared.book);
        let accepting = self.taking_answers();
        let bodies = shared.board.bodies();
        let mut removed = false;
        for (index, seq, press) in pending {
            if !accepting || !press.source.registered(self, &book) || !bodies.contains(&press.source.card) {
                texts[index].clear();
                removed = true;
                continue;
            }
            let mut cause = Cause { by_user: Some(press.pressed), ..Cause::default() };
            if cause.is_by_user() {
                self.user_at = self.user_at.max(cause.by_user);
                self.unopened = false;
                cause.click = Cause::by_a_press(press.seal).click;
            }
            self.causes.remember(seq, cause);
        }
        removed
    }

    pub(super) fn discard_replaced_answers(&mut self) {
        let before = self.queue.len();
        self.queue.retain(|queued| {
            if let Queued::User(_, _, Press::Body(press), _) = queued {
                return self.package.as_ref().is_some_and(|package| press.source.card.belongs_to(package));
            }
            let Queued::User(surface, _, _, Some(origin)) = queued else { return true };
            if surface.point != Point::Banner || origin.window.is_some()
                || self.package.as_ref().is_some_and(|now| origin.owner.ptr_eq(&Arc::downgrade(now)))
            {
                return true;
            }
            if self.user_at == origin.pressed {
                self.user_at = None;
            }
            false
        });
        if self.queue.len() != before {
            self.log("pending banner replies were discarded because the plugin was replaced");
        }
    }
}
