use std::{rc::Rc, time::Duration};

use app_shell_native::{Panel, Reason, Seen};
use futures::{
    channel::oneshot,
    future::{Either, select},
};
use gpui::{AnyWindowHandle, App, Context};

use super::{Desktop, DesktopDeed, Hiding, Made, Seat, close};
use crate::host::Standing;

pub(super) const DELIVERY_LIMIT: Duration = Duration::from_secs(3);

pub(crate) fn deliver<T: 'static>(
    panel: &Panel,
    cx: &mut Context<T>,
    work: impl FnOnce(&Panel) -> bool + 'static,
    finish: impl FnOnce(&mut T, bool, &mut Context<T>) + 'static,
) -> Rc<()> {
    let (send, done) = oneshot::channel();
    let ticket = receipt(cx, done, finish);
    let pending = Rc::downgrade(&ticket);
    panel.soon(move |panel| {
        if pending.upgrade().is_some() && panel.alive() {
            _ = send.send(work(panel));
        }
    });
    ticket
}

pub(crate) fn receipt<T: 'static>(
    cx: &mut Context<T>,
    done: oneshot::Receiver<bool>,
    finish: impl FnOnce(&mut T, bool, &mut Context<T>) + 'static,
) -> Rc<()> {
    let ticket = Rc::new(());
    let pending = Rc::downgrade(&ticket);
    cx.spawn(async move |owner, cx| {
        let deadline = cx.background_executor().timer(DELIVERY_LIMIT);
        let ok = matches!(
            select(done, Box::pin(deadline)).await,
            Either::Left((Ok(true), _))
        );
        if pending.upgrade().is_some() {
            drop(owner.update(cx, |owner, cx| finish(owner, ok, cx)));
        }
    })
    .detach();
    ticket
}

impl Seat {
    pub(super) fn close(mut self, cx: &mut App) {
        self.panel = self.panel.filter(Panel::alive);
        if let Some(window) = self.window
            && self.panel.as_ref().is_some_and(Panel::in_front)
        {
            cx.defer(move |cx| {
                drop(window.update(cx, |sheet, window, cx| {
                    sheet.desktop = gpui::WeakEntity::new_invalid();
                    sheet.pressed = None;
                    window.blur(cx);
                }));
            });
        }
        close(self, cx);
    }

    pub(super) fn visible(&self) -> bool {
        self.confirmed
            && self.at.is_some()
            && self.window.is_some()
            && self
                .panel
                .as_ref()
                .is_none_or(|panel| panel.alive() && panel.visible())
    }

    pub(super) fn keep_hidden(&mut self, wanted: bool) -> Hiding {
        let Some(panel) = &self.panel else {
            return if wanted { Hiding::Pending } else { Hiding::Unasked };
        };
        if wanted == (self.hiding == Hiding::Unasked) {
            self.hiding = match (panel.keep_out_of_pictures(wanted), wanted) {
                (_, false) => Hiding::Unasked,
                (true, true) => Hiding::Done,
                (false, true) => Hiding::Refused,
            };
        }
        self.hiding
    }

    pub(super) fn owns(&self, window: AnyWindowHandle) -> bool {
        self.window.map(AnyWindowHandle::from) == Some(window)
    }
}

impl Desktop {
    pub(super) fn replaced(&self, id: &str) -> bool {
        let Some(card) = self.cards.get(id) else {
            return true;
        };
        let seat = &self.seats[id];
        let Some(shown) = &seat.drawn else {
            return false;
        };
        shown.piece.plugin != card.plugin.as_str()
            || shown.piece.widget != card.widget.as_str()
            || (seat.window.is_none()
                && shown.is_drawn() != self.kind(&card.plugin, &card.widget).is_some())
    }

    pub(super) fn retry_failed(&mut self) {
        for seat in self.seats.values_mut() {
            seat.failed = false;
        }
    }

    pub(super) fn retire(&mut self, id: &str, cx: &mut App) {
        self.hold.take_if(|hold| hold.now.id == id);
        self.writing.take_if(|card| card == id);
        self.temporary.take_if(|card| card == id);
        if let Some(seat) = self.seats.remove(id) {
            self.size_for.take_if(|window| seat.owns(*window));
            seat.close(cx);
        }
    }

    pub(super) fn failed(&mut self, id: &str, cx: &mut Context<Self>) {
        let drawn = self.seats.get_mut(id).and_then(|seat| seat.drawn.take());
        self.retire(id, cx);
        self.seats.insert(
            id.to_owned(),
            Seat {
                failed: true,
                drawn,
                ..Seat::default()
            },
        );
        self.report(cx);
    }

    pub(super) fn ready(&mut self, id: &str, made: Made, cx: &mut Context<Self>) -> bool {
        let Some(seat) = self.seats.get_mut(id) else {
            return false;
        };
        if seat.making.take().is_none() || seat.window.is_some() {
            return false;
        }
        if !cx.windows().contains(&made.window.into())
            || !made.panel.as_ref().map_or(!self.needs_panel, Panel::alive)
        {
            self.failed(id, cx);
            return false;
        }
        seat.window = Some(made.window);
        seat.panel = made.panel;
        seat.drawn = None;
        self.sync(cx);
        true
    }

    pub(super) fn place(id: &str, seat: &mut Seat, through: bool, cx: &mut Context<Self>) {
        let at = seat.at;
        let Some(panel) = &seat.panel else {
            seat.confirmed = seat.window.is_some() && at.is_some();
            return;
        };
        let same = seat.put == at && seat.through == through;
        let settled =
            panel.alive() && panel.visible() == at.is_some() && seat.confirmed == at.is_some();
        if same && (seat.placing.is_some() || settled) {
            return;
        }
        let pass = through || seat.through != through || seat.placing.is_some();
        if seat.through != through {
            seat.settling = Rc::new(());
        }
        seat.through = through;
        seat.put = at;
        seat.confirmed &= at.is_some() && panel.alive() && panel.visible();
        let id = id.to_owned();
        seat.placing = Some(deliver(
            panel,
            cx,
            move |panel| {
                if pass {
                    panel.pass_through(through);
                }
                let Some(at) = at else {
                    if panel.in_front() {
                        panel.give_back_keyboard(Reason::Asked);
                    }
                    panel.show(false);
                    return panel.alive() && !panel.visible();
                };
                panel.fit(at);
                if !panel.visible() {
                    panel.show(true);
                    panel.settle();
                }
                panel.alive() && panel.visible() && panel.inside().overlap(&at).is_some()
            },
            move |desktop, ok, cx| desktop.placed(&id, ok, cx),
        ));
    }

    pub(super) fn placed(&mut self, id: &str, ok: bool, cx: &mut Context<Self>) {
        let Some(seat) = self.seats.get_mut(id) else {
            return;
        };
        seat.placing = None;
        let current = seat
            .panel
            .as_ref()
            .is_some_and(|panel| panel.alive() && panel.visible() == seat.at.is_some());
        if !ok || !current {
            self.failed(id, cx);
            return;
        }
        seat.confirmed = seat.at.is_some();
        self.report(cx);
    }

    pub(super) fn report(&mut self, cx: &mut Context<Self>) {
        if std::mem::replace(&mut self.reporting, true) {
            return;
        }
        let (desktop, host) = (cx.weak_entity(), self.host.clone());
        cx.defer(move |cx| {
            let change = desktop.update(cx, |desktop, cx| {
                desktop.reporting = false;
                let showing: Vec<_> = desktop
                    .spots
                    .iter()
                    .filter_map(|original| {
                        let spot = desktop.now(original);
                        let seat = desktop.seats.get(&spot.id)?;
                        seat.window?.read(cx).ok()?;
                        let drawn = seat.drawn.as_ref()?;
                        if seat.placing.is_some()
                            && !desktop.showing.iter().any(|old| old.id == drawn.piece.id)
                        {
                            return None;
                        }
                        let ready = drawn.kind.as_ref()?.standing == Standing::Ready;
                        (ready && desktop.desks[spot.ground].seen == Seen::Open && seat.visible())
                            .then(|| drawn.piece.clone())
                    })
                    .collect();
                if desktop.showing == showing {
                    return None;
                }
                desktop.showing.clone_from(&showing);
                Some(DesktopDeed::Showing(showing))
            });
            if let Ok(Some(deed)) = change {
                host.told(deed, cx);
            }
        });
    }
}
