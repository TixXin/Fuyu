use std::rc::Rc;

use gpui::{App, Context, FocusHandle, SharedString, Subscription, Window};

use super::{Hand, Opened};
use crate::{control::Choose, popup::{give_back, notify_later}};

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

pub(super) struct Session {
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
        Self {
            initial: hand.value.clone(),
            listen,
            _search: search,
            _left: Subscription::join(
                cx.on_focus_out(handle, window, |state, _, window, cx| state.cancel(window, cx)),
                cx.on_focus_lost(window, |state, window, cx| state.cancel(window, cx)),
            ),
            _activation: cx.observe_window_activation(window, |state, window, cx| {
                if !window.is_window_active() {
                    state.cancel(window, cx);
                }
            }),
            _release: cx.on_release(move |state, cx| {
                if let Some(listen) = state._heard.take().and_then(|session| session.listen) {
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |_, window, cx| listen(Selection::Cancelled, window, cx));
                    });
                }
            }),
        }
    }
}

impl Opened {
    fn end(&mut self) -> Option<Session> {
        self.open = false;
        self.search = None;
        self._heard.take()
    }

    pub(super) fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(session) = self.end() else { return };
        notify_later(cx);
        if let Some(listen) = session.listen {
            window.defer(cx, move |window, cx| listen(Selection::Cancelled, window, cx));
        }
    }
}

impl Hand {
    pub(super) fn finish(&self, picked: Option<SharedString>, window: &mut Window, cx: &mut App) {
        let closed = self.state.update(cx, |state, cx| {
            let session = state.end()?;
            cx.notify();
            Some((state.handle.clone(), session))
        });
        let Some((handle, session)) = closed else { return };
        give_back(handle, window, cx);
        if let Some(listen) = session.listen {
            let event = match picked {
                Some(id) if id == session.initial => Selection::Reselected(id),
                Some(id) => Selection::Changed(id),
                None => Selection::Cancelled,
            };
            listen(event, window, cx);
        } else if let (Some(id), Some(Listener::Change(on_pick))) = (picked, &self.on_pick)
            && id != self.value
        {
            on_pick(id, window, cx);
        }
    }
}
