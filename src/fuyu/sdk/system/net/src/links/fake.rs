use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};
use fuyu_system_base::Bytes;

use super::{Close, Dial, HangUp, Hold, Links, Listen, Listening, Send};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

/// What a plugin did with [`FakeLinks`].
#[derive(Debug, Default)]
pub struct Seen {
    /// What it listens with.
    pub listening: Option<Listen>,
    /// The ports it asked for, one after the other.
    pub asked: Vec<u16>,
    /// The ports another program has.
    pub taken: Vec<u16>,
    /// Listening fails with this code whatever the port.
    pub refuses: Option<&'static str>,
    /// What it dials.
    pub dials: Vec<Dial>,
    /// The links that are open. A test adds one before it tells the plugin.
    pub open: Vec<u64>,
    /// What it sent.
    pub sent: Vec<(u64, String)>,
    /// Binary frames it sent.
    pub sent_binary: Vec<(u64, Bytes)>,
    /// How long it holds which link.
    pub holds: Vec<(u64, u32)>,
    /// The links it closed.
    pub closed: Vec<(u64, u16, String)>,
}

/// Links for plugin tests. Nothing is connected: a test says what happens and looks at what the
/// plugin did.
#[derive(Default)]
pub struct FakeLinks(Mutex<Seen>);

impl FakeLinks {
    /// What the plugin did, to look at or to change.
    pub fn seen(&self) -> MutexGuard<'_, Seen> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn ready<'a, T: std::marker::Send + 'a>(answer: Result<T, Failure>) -> Reply<'a, T> {
    Box::pin(async move { answer })
}

impl Links for FakeLinks {
    fn listen(&self, _: Caller, listen: Listen) -> Reply<'_, Listening> {
        let mut seen = self.seen();
        seen.asked.push(listen.port);
        let taken = seen.taken.contains(&listen.port);
        if let Some(code) = seen.refuses.or(taken.then_some(super::codes::TAKEN)) {
            return ready(Err(Failure::new(code, "the port cannot be opened")));
        }
        let port = listen.port;
        seen.listening = Some(listen);
        ready(Ok(Listening { port }))
    }

    fn unlisten(&self, _: Caller, (): ()) -> Reply<'_, ()> {
        self.seen().listening = None;
        ready(Ok(()))
    }

    fn dial(&self, _: Caller, dial: Dial) -> Reply<'_, ()> {
        let mut seen = self.seen();
        seen.dials.retain(|one| one.name != dial.name);
        seen.dials.push(dial);
        ready(Ok(()))
    }

    fn hang_up(&self, _: Caller, hang_up: HangUp) -> Reply<'_, ()> {
        self.seen().dials.retain(|one| one.name != hang_up.name);
        ready(Ok(()))
    }

    fn send(&self, _: Caller, send: Send) -> Reply<'_, ()> {
        if send.binary.is_some() && !send.text.is_empty() {
            return ready(Err(Failure::new(
                Failure::BAD_PARAMS,
                "a message is either text or binary",
            )));
        }
        let size = send
            .binary
            .as_ref()
            .map_or(send.text.len(), |bytes| bytes.0.len());
        if size > super::MAX_MESSAGE as usize {
            return ready(Err(Failure::new(
                Failure::BAD_PARAMS,
                "a message is too large",
            )));
        }
        let mut seen = self.seen();
        if !seen.open.contains(&send.link) {
            return ready(Err(Failure::new("gone", "the link is closed")));
        }
        if let Some(data) = send.binary {
            seen.sent_binary.push((send.link, data));
        } else {
            seen.sent.push((send.link, send.text));
        }
        ready(Ok(()))
    }

    fn hold(&self, _: Caller, hold: Hold) -> Reply<'_, ()> {
        self.seen().holds.push((hold.link, hold.for_ms));
        ready(Ok(()))
    }

    fn close(&self, _: Caller, close: Close) -> Reply<'_, ()> {
        let mut seen = self.seen();
        if seen.open.contains(&close.link) {
            seen.open.retain(|link| *link != close.link);
            seen.closed.push((close.link, close.code, close.reason));
        }
        ready(Ok(()))
    }

    fn list(&self, _: Caller, (): ()) -> Reply<'_, Vec<u64>> {
        ready(Ok(self.seen().open.clone()))
    }
}
