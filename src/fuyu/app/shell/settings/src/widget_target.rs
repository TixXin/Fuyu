use std::sync::{Arc, Mutex, PoisonError, Weak};

use app_shell_core::board::layout::Settings;
use gpui::App;

use crate::{Target, Watching};

mod visit;

pub use visit::CheckedVisit;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Desktop,
    Home,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    pub place: Place,
    pub plugin: String,
    pub widget: String,
    pub stored_id: String,
    pub sdk_instance: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WidgetTarget {
    pub identity: Identity,
    pub settings: Settings,
    pub revision: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Failure {
    Missing,
    Replaced,
    Unavailable,
    Conflict,
    Superseded,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Destination {
    Classic,
    Fresh,
}

pub enum Opening {
    Ordinary(Target),
    Fresh,
    Widget(Request),
    Conflict(Request),
    Invalid(Failure),
}

pub type Selection = Result<WidgetTarget, Failure>;
type Consumer = dyn Fn(Opening, &mut App) + Send + Sync;
type Read = dyn Fn(&Identity, &App) -> Selection;

pub struct Pending {
    selection: Selection,
    session: Session,
}

struct Session {
    ticket: Weak<()>,
    consumer: Option<Weak<Consumer>>,
}

impl Session {
    fn is_current(&self) -> bool {
        self.ticket.upgrade().is_some()
            && self.consumer.as_ref().is_none_or(|consumer| consumer.upgrade().is_some())
    }
}

pub struct Request {
    target: WidgetTarget,
    session: Session,
    read: Box<Read>,
}

impl Request {
    pub fn target(&self) -> &WidgetTarget {
        &self.target
    }

    fn current(&self, cx: &App) -> Selection {
        if !self.session.is_current() {
            return Err(Failure::Superseded);
        }
        let identity = &self.target.identity;
        let current = (self.read)(identity, cx);
        if !self.session.is_current() {
            return Err(Failure::Superseded);
        }
        let current = current?;
        if current.identity != *identity {
            return Err(Failure::Replaced);
        }
        Ok(current)
    }

    pub fn check(&self, cx: &App) -> Result<(), Failure> {
        if self.current(cx)? != self.target {
            return Err(Failure::Conflict);
        }
        Ok(())
    }

    pub fn refresh(&mut self, cx: &App) -> Result<&WidgetTarget, Failure> {
        self.target = self.current(cx)?;
        Ok(self.target())
    }
}

#[derive(Default)]
struct State {
    classic: Option<Weak<Consumer>>,
    fresh: Option<Weak<Consumer>>,
    active: Option<(Destination, Arc<()>)>,
}

impl State {
    fn slot(&mut self, destination: Destination) -> &mut Option<Weak<Consumer>> {
        match destination {
            Destination::Classic => &mut self.classic,
            Destination::Fresh => &mut self.fresh,
        }
    }

    fn ordinary(&mut self, destination: Destination) -> Option<Arc<Consumer>> {
        self.active = None;
        self.slot(destination).as_ref().and_then(Weak::upgrade)
    }
}

#[derive(Default)]
pub struct Openings(Mutex<State>);

impl Openings {
    #[must_use = "keep the subscription until the settings window closes"]
    pub fn subscribe(
        &self,
        destination: Destination,
        receive: impl Fn(Opening, &mut App) + Send + Sync + 'static,
    ) -> Watching {
        let consumer: Arc<Consumer> = Arc::new(receive);
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if state.active.as_ref().is_some_and(|(owner, _)| *owner == destination) {
            state.active = None;
        }
        *state.slot(destination) = Some(Arc::downgrade(&consumer));
        Box::new(consumer)
    }

    pub fn begin(&self, destination: Destination, selection: Selection) -> Pending {
        let mut state = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let consumer = state.slot(destination).clone().filter(|weak| weak.strong_count() != 0);
        let active = Arc::new(());
        let ticket = Arc::downgrade(&active);
        state.active = Some((destination, active));
        Pending { selection, session: Session { ticket, consumer } }
    }

    pub fn ordinary(&self, target: &Target, cx: &mut App) {
        let consumer = self.0.lock().unwrap_or_else(PoisonError::into_inner).ordinary(Destination::Classic);
        if let Some(consumer) = consumer {
            consumer(Opening::Ordinary(target.clone()), cx);
        }
    }

    pub fn fresh(&self, cx: &mut App) {
        let consumer = self.0.lock().unwrap_or_else(PoisonError::into_inner).ordinary(Destination::Fresh);
        if let Some(consumer) = consumer {
            consumer(Opening::Fresh, cx);
        }
    }
}

impl Pending {
    pub fn target(&self) -> Option<&WidgetTarget> {
        self.selection.as_ref().ok()
    }

    pub fn deliver(
        self,
        read: impl Fn(&Identity, &App) -> Selection + 'static,
        cx: &mut App,
    ) -> Result<Option<Target>, Failure> {
        self.deliver_checked(read, cx).map(|fallback| {
            fallback.map(|request| Target::Plugin(request.target.identity.plugin))
        })
    }

    pub fn deliver_checked(
        self,
        read: impl Fn(&Identity, &App) -> Selection + 'static,
        cx: &mut App,
    ) -> Result<Option<Request>, Failure> {
        if !self.session.is_current() {
            return Err(Failure::Superseded);
        }
        let receiver = match &self.session.consumer {
            Some(consumer) => Some(consumer.upgrade().ok_or(Failure::Superseded)?),
            None => None,
        };
        let target = self.selection.inspect_err(|error| {
            if let Some(receiver) = &receiver {
                receiver(Opening::Invalid(*error), cx);
            }
        })?;
        let request = Request { target, session: self.session, read: Box::new(read) };
        let status = request.check(cx);
        let Some(receiver) = receiver else {
            status?;
            return Ok(Some(request));
        };
        let opening = match status {
            Ok(()) => Opening::Widget(request),
            Err(Failure::Conflict) => Opening::Conflict(request),
            Err(Failure::Superseded) => return Err(Failure::Superseded),
            Err(error) => Opening::Invalid(error),
        };
        receiver(opening, cx);
        status.map(|()| None)
    }
}

#[cfg(test)]
mod tests;
