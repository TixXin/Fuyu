use std::{cell::Cell, rc::Rc, sync::{Arc, Weak}};

use app_kernel::{Plugin, PluginState, Status};
use fuyu_api::{Frame, Manifest};

use super::super::{App, At, Bridge, Flight, Piece, Queued, Refresh, Request, matching_install};
use crate::plugins::pages::is_dark;

pub(super) struct Redraw {
    manifest: Weak<Manifest>,
    since: u64,
    requested: Cell<Option<Demand>>,
}

#[derive(Clone, Copy)]
enum Demand {
    Deferred,
    RunningAfterPost,
}

impl Redraw {
    pub(super) fn new(plugin: &Plugin) -> Option<Rc<Self>> {
        Some(Rc::new(Self {
            manifest: Arc::downgrade(plugin.manifest.as_ref()?),
            since: plugin.since,
            requested: Cell::new(None),
        }))
    }

    pub(super) fn matches(&self, owner: &PluginState) -> bool {
        owner.since == self.since && self.manifest.upgrade()
            .is_some_and(|manifest| owner.matches_manifest(&manifest) == Some(true))
    }

    pub(super) fn requested_while_running(&self) -> bool {
        matches!(self.requested.get(), Some(Demand::RunningAfterPost))
    }
}

impl Refresh {
    pub(in crate::plugins::refresh) fn defer_redraw(&mut self, at: &At, owner: &PluginState) -> bool {
        let receipt = self.resume.receipts.get(at);
        let Some(redraw) = receipt.map(|pending| &pending.redraw)
            .or_else(|| self.resume.waiting.get(at).map(|pending| &pending.redraw))
        else { return false };
        if redraw.matches(owner) {
            let demand = if receipt.is_some() && owner.status == Some(Status::Running) {
                Demand::RunningAfterPost
            } else {
                Demand::Deferred
            };
            redraw.requested.set(Some(demand));
            self.flights.remove(at);
        } else {
            self.resume.cancel(at);
        }
        true
    }
}

impl Bridge {
    pub(super) fn draw_resumed(
        &self, at: &At, piece: Piece, owner: PluginState, redraw: &Redraw, cx: &mut App,
    ) {
        if redraw.requested.get().is_none() {
            let drawing = self.refresh.borrow().flights.get(at).and_then(Flight::latest_owner)
                .is_some_and(|queued| redraw.matches(queued));
            if self.face(at).is_some() || self.failed.borrow().contains(at) || drawing {
                return;
            }
        }
        let Some(kernel) = self.kernel() else { return };
        let Some(now) = matching_install(&kernel, at, &owner) else { return };
        if now.since != owner.since || now.update_pending || now.status != Some(Status::Running) { return; }
        let widget = self.context_for(&piece, cx);
        let frame = Frame::new(piece.room.width as u32, piece.room.height as u32, is_dark(cx));
        let request = Request { frame, widget: Some((piece, Box::new(widget))), escaped: 0, retry: false };
        let job = Queued { owner: Arc::new(now), request, manual: false };
        self.schedule_draw(kernel, at.clone(), job, cx);
    }
}
