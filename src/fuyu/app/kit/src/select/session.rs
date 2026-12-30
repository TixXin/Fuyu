use std::{cell::Cell, rc::Rc};

use gpui::{App, Context, Entity, FocusHandle, SharedString, Subscription, Window};

use super::{Hand, Opened};
use crate::{control::Choose, popup::{give_back, notify_later}};
use crate::shortcut::picking::Picking;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selection {
    Opened,
    Changed(SharedString),
    Reselected(SharedString),
    Cancelled,
}

#[derive(Clone)]
pub(super) enum Listener {
    Change(Choose<SharedString>),
    Selection(Choose<Selection>),
}

pub(super) enum Tracking {
    Active(Session),
    Cancelled(Rc<Cell<Option<Choose<Selection>>>>),
}

pub(super) struct Session {
    picking: Rc<Picking>,
    initial: SharedString,
    listen: Option<Choose<Selection>>,
    _search: Option<Subscription>,
    _left: Subscription,
    _activation: Subscription,
    _release: Subscription,
}

impl Session {
    pub(super) fn new(
        hand: &Hand, search: Option<Subscription>, handle: &FocusHandle,
        window: &mut Window, cx: &mut Context<Opened>,
    ) -> Self {
        let listen = match &hand.on_pick {
            Some(Listener::Selection(listen)) => Some(Rc::clone(listen)),
            _ => None,
        };
        let owner = window.window_handle();
        let picking = Picking::start(window, cx);
        let (left, lost, activation, release) = (picking.current(), picking.current(), picking.current(), picking.current());
        Self {
            picking,
            initial: hand.value.clone(),
            listen,
            _search: search,
            _left: Subscription::join(
                cx.on_focus_out(handle, window, move |state, _, window, cx| {
                    if left() { state.cancel(window, cx); }
                }),
                cx.on_focus_lost(window, move |state, window, cx| {
                    if lost() { state.cancel(window, cx); }
                }),
            ),
            _activation: cx.observe_window_activation(window, move |state, window, cx| {
                if activation() && !window.is_window_active() {
                    state.cancel(window, cx);
                }
            }),
            _release: cx.on_release(move |state, cx| {
                if release() && let Some((_, Some(listen))) = state.end() {
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |_, window, cx| listen(Selection::Cancelled, window, cx));
                    });
                }
            }),
        }
    }
}

impl Opened {
    pub(super) fn current(&self) -> impl Fn() -> bool + Clone + use<> {
        let active = match &self._heard {
            Some(Tracking::Active(session)) => Some(session.picking.current()),
            _ => None,
        };
        move || active.as_ref().is_none_or(|current| current())
    }

    pub(super) fn pending_cancel(&self) -> Option<Choose<Selection>> {
        match &self._heard {
            Some(Tracking::Cancelled(listener)) => listener.take(),
            _ => None,
        }
    }

    fn end(&mut self) -> Option<(SharedString, Option<Choose<Selection>>)> {
        if !self.open {
            return None;
        }
        self.open = false;
        self.search = None;
        let Tracking::Active(session) = self._heard.take()? else { return None };
        Some((session.initial, session.listen))
    }

    pub(super) fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some((_, listen)) = self.end() else { return };
        notify_later(cx);
        if let Some(listen) = listen {
            let pending = Rc::new(Cell::new(Some(listen)));
            self._heard = Some(Tracking::Cancelled(Rc::clone(&pending)));
            window.defer(cx, move |window, cx| {
                if let Some(listen) = pending.take() {
                    listen(Selection::Cancelled, window, cx);
                }
            });
        }
    }

    pub(super) fn finish(state: &Entity<Self>, picked: Option<(&Hand, SharedString)>, window: &mut Window, cx: &mut App) {
        let closed = state.update(cx, |state, cx| {
            let finished = state.end()?;
            cx.notify();
            Some((state.handle.clone(), finished))
        });
        let Some((handle, (initial, listen))) = closed else { return };
        give_back(handle, window, cx);
        if let Some(listen) = listen {
            let event = match picked {
                Some((_, id)) if id == initial => Selection::Reselected(id),
                Some((_, id)) => Selection::Changed(id),
                None => Selection::Cancelled,
            };
            listen(event, window, cx);
        } else if let Some((hand, id)) = picked
            && let Some(Listener::Change(on_pick)) = &hand.on_pick
            && id != hand.value
        {
            on_pick(id, window, cx);
        }
    }
}
