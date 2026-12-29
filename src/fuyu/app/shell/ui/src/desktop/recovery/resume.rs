use app_shell_core::desktop::plan::Spot;
use app_shell_native::Seen;
use gpui::{App, Entity, EventEmitter, Subscription};

use super::{Desktop, Hiding};
use crate::{board::Piece, host::Standing};

#[cfg(test)]
mod tests;

pub(super) struct Reported;

impl EventEmitter<Reported> for Desktop {}

impl Desktop {
    pub(super) fn reported_piece(&self, original: &Spot, cx: &App) -> Option<&Piece> {
        let spot = self.now(original);
        let seat = self.seats.get(&spot.id)?;
        seat.window?.read(cx).ok()?;
        let drawn = seat.drawn.as_ref()?;
        if seat.placing.is_some() && !self.showing.iter().any(|old| old.id == drawn.piece.id) {
            return None;
        }
        let ready = drawn.kind.as_ref()?.standing == Standing::Ready;
        (ready && self.desks.get(spot.ground)?.seen == Seen::Open && seat.visible())
            .then_some(&drawn.piece)
    }

    fn confirmed_piece(&self, id: &str, cx: &App) -> Option<Piece> {
        let seat = self.seats.get(id)?;
        let spot = self.spots.iter().find(|spot| spot.id == id)?;
        let piece = self.reported_piece(spot, cx)?;
        let card = self.cards.get(id)?;
        (self.settings.on
            && !self.awaiting_desks
            && (!self.needs_panel || seat.panel.is_some())
            && !seat.failed
            && seat.placing.is_none()
            && !matches!(seat.drawn.as_ref()?.hiding, Hiding::Pending | Hiding::Refused)
            && piece.id == id
            && piece.plugin == card.plugin.as_str()
            && piece.widget == card.widget.as_str()
            && self.showing.contains(piece))
            .then(|| piece.clone())
    }

    pub fn confirm_shown(
        desktop: &Entity<Self>,
        id: &str,
        cx: &mut App,
        done: impl FnOnce(Option<Piece>, &mut App) + 'static,
    ) -> Option<Subscription> {
        let here = desktop.read(cx);
        let old = here.showing.iter().find(|piece| piece.id == id)?;
        let window = here.seats.get(id)?.window?;
        let waiting = |desk: &Self, id: &str| {
            desk.reporting || desk.awaiting_desks || desk.seats.get(id).is_some_and(|seat| seat.placing.is_some())
        };
        if !waiting(here, id) {
            done(here.confirmed_piece(id, cx), cx);
            return None;
        }
        let id = old.id.clone();
        let mut done = Some(done);
        Some(cx.subscribe(desktop, move |desktop, _: &Reported, cx| {
            let here = desktop.read(cx);
            if !waiting(here, &id) && let Some(done) = done.take() {
                let same = here.seats.get(&*id).is_some_and(|seat| seat.owns(window.into()));
                let piece = same.then(|| here.confirmed_piece(&id, cx)).flatten();
                done(piece, cx);
            }
        }))
    }
}
