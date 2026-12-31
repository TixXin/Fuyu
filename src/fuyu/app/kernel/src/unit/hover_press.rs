use std::sync::{Arc, Weak, atomic::Ordering};

use fuyu_api::{Point, Surface, UserAct, view};
use tokio::{sync::{mpsc, oneshot}, time::Instant};

use super::{ActOrigin, Msg, Queued, Status, Unit};
use crate::{
    AnswerOutcome::{self, NotQueued, Stale},
    Kernel, Package, Placed, PluginState, board::{self, Board}, lock,
    shared::{Book, Shared, UnitHandle},
};

pub(crate) struct HoverPress {
    placed: Placed,
    target: HoverTarget,
    origin: ActOrigin,
}

enum HoverTarget {
    Body,
    Plain(usize),
    Sealed(usize),
}

impl HoverTarget {
    fn action(self, card: view::Hover) -> Option<(view::Action, String)> {
        let button = |index| card.buttons.into_iter().nth(index).and_then(board::button_action);
        match self {
            Self::Body => (!card.on.is_empty()).then_some((card.on, String::new())),
            Self::Plain(index) => button(index).filter(|(_, seal)| seal.is_empty()),
            Self::Sealed(index) => button(index).filter(|(_, seal)| !seal.is_empty()),
        }
    }
}

fn current(board: &Board, placed: &Placed) -> bool {
    placed.surface.point == Point::Hover && board.at(Point::Hover).iter().any(|now| {
        now.plugin == placed.plugin && now.surface == placed.surface
            && now.revision == placed.revision && Arc::ptr_eq(&now.content, &placed.content)
    })
}

impl Shared {
    fn hover_target<'a>(
        &self, book: &'a Book, plugin: &str, owner: &Weak<Package>,
    ) -> Result<&'a UnitHandle, AnswerOutcome> {
        let package = book.packages.get(plugin).ok_or(Stale)?;
        let entry = book.roster.plugins.get(plugin).ok_or(Stale)?;
        if !owner.ptr_eq(&Arc::downgrade(package)) || package.manifest.id != plugin
            || package.manifest.version != entry.version || package.manifest.runtime != entry.runtime
            || package.folder != self.packages().join(&entry.folder)
        {
            return Err(Stale);
        }
        let unit = book.units.get(plugin).ok_or(NotQueued)?;
        if !book.roster.on(plugin) || entry.updating.is_some() || package.code.is_none() || unit.tx.is_closed() {
            return Err(NotQueued);
        }
        Ok(unit)
    }
}

impl Kernel {
    pub fn hover_owner(&self, plugin: &str, expected: &PluginState) -> Option<Weak<Package>> {
        let book = lock(&self.0.book);
        let package = book.packages.get(plugin)?;
        (expected.matches_manifest(&package.manifest) == Some(true)).then(|| Arc::downgrade(package))
    }

    pub fn press_hover(
        &self, placed: &Placed, owner: &Weak<Package>, button: usize,
    ) -> oneshot::Receiver<AnswerOutcome> {
        self.submit_hover(placed, owner, HoverTarget::Sealed(button))
    }

    pub fn press_hover_body(
        &self, placed: &Placed, owner: &Weak<Package>,
    ) -> oneshot::Receiver<AnswerOutcome> {
        self.submit_hover(placed, owner, HoverTarget::Body)
    }

    pub fn press_hover_plain(
        &self, placed: &Placed, owner: &Weak<Package>, button: usize,
    ) -> oneshot::Receiver<AnswerOutcome> {
        self.submit_hover(placed, owner, HoverTarget::Plain(button))
    }

    fn submit_hover(
        &self, placed: &Placed, owner: &Weak<Package>, target: HoverTarget,
    ) -> oneshot::Receiver<AnswerOutcome> {
        let pressed = Instant::now();
        let (reply, receipt) = oneshot::channel();
        let waits = !matches!(target, HoverTarget::Sealed(_));
        let origin = ActOrigin { owner: owner.clone(), pressed: Some(pressed), window: None };
        let press = HoverPress { placed: placed.clone(), target, origin };
        match self.0.hover_sender(placed, owner, false) {
            Err(None) if waits => {
                let shared = Arc::clone(&self.0);
                self.0.runtime.spawn(async move {
                    let sender = shared.hover_sender(&press.placed, &press.origin.owner, true);
                    deliver(sender, press, reply);
                });
            }
            sender => deliver(sender, press, reply),
        }
        receipt
    }
}

fn deliver(
    sender: Result<mpsc::UnboundedSender<Msg>, Option<AnswerOutcome>>, press: HoverPress,
    reply: oneshot::Sender<AnswerOutcome>,
) {
    match sender {
        Ok(tx) => {
            if let Err(error) = tx.send(Msg::HoverPress(press, reply))
                && let Msg::HoverPress(_, reply) = error.0
            {
                let _ = reply.send(NotQueued);
            }
        }
        Err(outcome) => {
            let _ = reply.send(outcome.unwrap_or(NotQueued));
        }
    }
}

impl Shared {
    fn hover_sender(
        &self, placed: &Placed, owner: &Weak<Package>, wait: bool,
    ) -> Result<mpsc::UnboundedSender<Msg>, Option<AnswerOutcome>> {
        if !current(&self.board, placed) {
            return Err(Some(Stale));
        }
        if self.closing.load(Ordering::SeqCst) {
            return Err(Some(NotQueued));
        }
        let book = if wait { lock(&self.book) } else { self.book.try_lock().map_err(|_| None)? };
        let unit = self.hover_target(&book, &placed.plugin, owner)?;
        let status = if wait { lock(&unit.status) } else { unit.status.try_lock().map_err(|_| None)? };
        if !matches!(*status, Status::Idle | Status::Running) {
            return Err(Some(NotQueued));
        }
        Ok(unit.tx.clone())
    }
}

impl ActOrigin {
    pub(super) fn is_hover(&self, surface: &Surface) -> bool {
        surface.point == Point::Hover && self.window.is_none()
    }
}

impl Unit {
    fn registered_hover(&self, book: &Book) -> Result<(), AnswerOutcome> {
        let package = self.package.as_ref().ok_or(Stale)?;
        let unit = self.shared.hover_target(book, &self.id, &Arc::downgrade(package))?;
        if !unit.tx.same_channel(&self.tx) || self.is_closing() || self.trial.is_some() {
            return Err(NotQueued);
        }
        Ok(())
    }

    pub(super) fn taking_hover(&self) -> bool {
        let running = matches!(*lock(&self.status), Status::Running);
        running && self.registered_hover(&lock(&self.shared.book)).is_ok()
    }

    pub(super) fn enqueue_hover(&mut self, press: HoverPress) -> AnswerOutcome {
        let HoverPress { placed, target, origin } = press;
        if placed.plugin != self.id || !self.owns_press(&placed.surface, &origin)
            || !current(&self.shared.board, &placed) || placed.content.get().len() > view::BYTE_LIMIT
        {
            return Stale;
        }
        let Ok(card) = serde_json::from_str::<view::Hover>(placed.content.get()) else { return Stale };
        let Some((action, seal)) = target.action(card) else { return Stale };
        if !self.taking_answers() {
            return NotQueued;
        }
        let shared = Arc::clone(&self.shared);
        let book = lock(&shared.book);
        if let Err(outcome) = self.registered_hover(&book) {
            return outcome;
        }
        if self.user(placed.surface, UserAct::new(action), seal, Some(origin)) {
            AnswerOutcome::Queued
        } else {
            NotQueued
        }
    }

    pub(super) fn discard_replaced_hovers(&mut self) {
        self.queue.retain(|queued| {
            let Queued::User(surface, _, _, Some(origin)) = queued else { return true };
            !origin.is_hover(surface)
                || self.package.as_ref().is_some_and(|now| origin.owner.ptr_eq(&Arc::downgrade(now)))
        });
    }
}

#[cfg(test)]
mod tests;
