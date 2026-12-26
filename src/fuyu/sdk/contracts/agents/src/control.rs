//! `agents.control/v1`: talk to a session and mark it. The AI sessions plugin provides it.
//!
//! Call [`ControlV1::send`] and [`ControlV1::interrupt`] only for something the user just did: they
//! type into the user's terminal or continue the conversation.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

use crate::agents::Key;

/// The service name.
pub const SERVICE: &str = "agents.control/v1";

/// The most bytes of one message.
pub const MAX_TEXT: usize = 32 * 1024;

/// Why something cannot be done to a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum No {
    /// It runs on another computer.
    Remote,
    /// It waits for an answer or an approval: typed words would land in that question.
    Busy,
    /// It is at work, and this way in cannot add to the turn at hand.
    Working,
    /// It is not at work, so there is nothing to stop.
    Idle,
    /// Nothing reaches where it runs.
    NoChannel,
    /// Its editor lacks the Fuyu extension.
    NoExtension,
    /// The text is empty or holds control characters.
    BadText,
    /// The text is longer than [`MAX_TEXT`].
    TooLong,
    /// The way there did not take it.
    Failed,
    /// No such session is known, or the reason is newer than this plugin.
    #[serde(other)]
    Unknown,
}

/// Which way the words take.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Via {
    /// Typed into its tmux pane.
    Tmux,
    /// Typed into its WezTerm pane.
    Wezterm,
    /// Typed into its editor terminal by the Fuyu extension.
    Editor,
    /// The conversation is continued by the agent's own command line, out of sight.
    CommandLine,
    #[serde(other)]
    Unknown,
}

/// What can be done to a session now. Ask again when its status changes.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Can {
    /// The way a message would go; none when it cannot be sent.
    pub send: Option<Via>,
    /// Why it cannot; none when it can.
    pub no_send: Option<No>,
    /// Why the turn cannot be stopped; none when it can.
    pub no_interrupt: Option<No>,
}

impl Can {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Can {
    with_send => send: Option<Via>,
    with_no_send => no_send: Option<No>,
    with_no_interrupt => no_interrupt: Option<No>,
});

/// A message for a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Say {
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`crate::Session::id`].
    pub id: String,
    /// What to say; lines are kept.
    pub text: String,
}

impl Say {
    pub const fn new(agent: String, id: String, text: String) -> Self {
        Self { agent, id, text }
    }
}

/// What became of a message or an interrupt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Outcome {
    /// The way it went; none when it did not.
    pub via: Option<Via>,
    /// Why it did not; none when it went.
    pub no: Option<No>,
}

impl Outcome {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Outcome { with_via => via: Option<Via>, with_no => no: Option<No> });

/// A mark set on a session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Mark {
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`crate::Session::id`].
    pub id: String,
    /// Set it or take it back.
    pub on: bool,
}

impl Mark {
    pub const fn new(agent: String, id: String, on: bool) -> Self {
        Self { agent, id, on }
    }
}

service! {
    /// Talking to sessions and marking them.
    pub trait Control as ControlV1 = "agents.control/v1" {
        /// What can be done to a session now.
        async fn can(Key) -> Can;
        /// Say something to a session and press Enter.
        async fn send(Say) -> Outcome, within 600;
        /// Stop the turn at hand, as pressing Escape in its terminal does.
        async fn interrupt(Key) -> Outcome;
        /// Put a session away, or bring it back. It comes back by itself when a new turn starts.
        async fn archive(Mark) -> ();
        /// Keep a session at the top of the list.
        async fn pin(Mark) -> ();
        /// The user has seen what a session last said or asked.
        async fn seen(Key) -> ();
    }
}

/// For tests of plugins that talk to sessions: it records what was asked and answers what the test
/// set.
#[derive(Default)]
pub struct FakeControl {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    can: Can,
    outcome: Outcome,
    said: Vec<Say>,
    stopped: Vec<Key>,
    archived: Vec<Mark>,
    pinned: Vec<Mark>,
    seen: Vec<Key>,
}

impl FakeControl {
    /// What [`Control::can`] answers from here on.
    pub fn set_can(&self, can: Can) {
        self.lock().can = can;
    }

    /// What sending and interrupting answer from here on.
    pub fn answer(&self, outcome: Outcome) {
        self.lock().outcome = outcome;
    }

    /// Every message asked to be sent.
    pub fn said(&self) -> Vec<Say> {
        self.lock().said.clone()
    }

    /// Every turn asked to be stopped.
    pub fn stopped(&self) -> Vec<Key> {
        self.lock().stopped.clone()
    }

    /// Every archive mark set.
    pub fn archived(&self) -> Vec<Mark> {
        self.lock().archived.clone()
    }

    /// Every pin mark set.
    pub fn pinned(&self) -> Vec<Mark> {
        self.lock().pinned.clone()
    }

    /// Every session marked as seen.
    pub fn marked_seen(&self) -> Vec<Key> {
        self.lock().seen.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Control for FakeControl {
    fn can(&self, _caller: Caller, _request: Key) -> BoxFuture<'_, Result<Can, Failure>> {
        let can = self.lock().can.clone();
        Box::pin(async move { Ok(can) })
    }

    fn send(&self, _caller: Caller, request: Say) -> BoxFuture<'_, Result<Outcome, Failure>> {
        let mut held = self.lock();
        held.said.push(request);
        let outcome = held.outcome.clone();
        Box::pin(async move { Ok(outcome) })
    }

    fn interrupt(&self, _caller: Caller, request: Key) -> BoxFuture<'_, Result<Outcome, Failure>> {
        let mut held = self.lock();
        held.stopped.push(request);
        let outcome = held.outcome.clone();
        Box::pin(async move { Ok(outcome) })
    }

    fn archive(&self, _caller: Caller, request: Mark) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().archived.push(request);
        Box::pin(async { Ok(()) })
    }

    fn pin(&self, _caller: Caller, request: Mark) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().pinned.push(request);
        Box::pin(async { Ok(()) })
    }

    fn seen(&self, _caller: Caller, request: Key) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().seen.push(request);
        Box::pin(async { Ok(()) })
    }
}
