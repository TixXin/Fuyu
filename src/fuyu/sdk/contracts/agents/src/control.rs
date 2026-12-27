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

/// How an agent handles tool permissions in a newly started session.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum PermissionMode {
    /// Ask for approvals by the agent's normal policy.
    #[default]
    Default,
    /// Allow file edits without asking each time.
    AcceptEdits,
    /// Plan only before making edits.
    Plan,
    #[serde(other)]
    Unknown,
}

/// Who asks what new sessions can be started.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct NewSessionAsk {
    /// Paired device identifier when asked on behalf of a phone; empty on this computer.
    pub device: String,
}

impl NewSessionAsk {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(NewSessionAsk { with_device => device: String });

/// A folder where a new session may be started.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct NewSessionDir {
    /// Identifier passed as [`StartSession::dir_id`].
    pub id: String,
    /// Short display label.
    pub label: String,
    /// Display or full path of the working folder.
    pub path: String,
}

impl NewSessionDir {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(NewSessionDir {
    with_id => id: String,
    with_label => label: String,
    with_path => path: String,
});

/// An agent program that can start a new session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct NewSessionAgent {
    /// Agent identifier, such as `claudeCode` or `codex`, matching [`crate::Session::agent`].
    pub agent: String,
    /// Permission modes offered for a new session of this agent.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub permission_modes: Vec<PermissionMode>,
    /// Effort levels offered by this agent; empty when it has none.
    pub effort_options: Vec<String>,
}

impl NewSessionAgent {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(NewSessionAgent {
    with_agent => agent: String,
    with_permission_modes => permission_modes: Vec<PermissionMode>,
    with_effort_options => effort_options: Vec<String>,
});

/// Rate and concurrency limits for starting new sessions.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct NewSessionLimits {
    /// Minimum milliseconds between two launches.
    pub min_interval_ms: u64,
    /// Most launches allowed within ten minutes.
    pub per_ten_minutes: u32,
    /// Most launches allowed within twenty-four hours.
    pub per_day: u32,
    /// Most sessions started this way that may run at once.
    pub max_running: u32,
}

impl NewSessionLimits {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(NewSessionLimits {
    with_min_interval_ms => min_interval_ms: u64,
    with_per_ten_minutes => per_ten_minutes: u32,
    with_per_day => per_day: u32,
    with_max_running => max_running: u32,
});

/// What new sessions can be started right now.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct NewSessionOptions {
    /// Whether new sessions can be started.
    pub allowed: bool,
    /// Folders that can be picked.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub dirs: Vec<NewSessionDir>,
    /// Installed and configured agents that can be picked.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub agents: Vec<NewSessionAgent>,
    /// Launch rate limits, when enforced.
    pub limits: Option<NewSessionLimits>,
}

impl NewSessionOptions {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(NewSessionOptions {
    with_allowed => allowed: bool,
    with_dirs => dirs: Vec<NewSessionDir>,
    with_agents => agents: Vec<NewSessionAgent>,
    with_limits => limits: Option<NewSessionLimits>,
});

/// A request to start a new session with its first prompt.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct StartSession {
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`NewSessionDir::id`] chosen from [`NewSessionOptions::dirs`]; empty when `folder` is used.
    pub dir_id: String,
    /// Direct working folder path for a local caller; empty when `dir_id` is used.
    pub folder: String,
    /// Initial prompt text, at most [`MAX_TEXT`] bytes.
    pub text: String,
    /// Requested permission mode; none uses [`PermissionMode::Default`].
    pub permission_mode: Option<PermissionMode>,
    /// Requested effort level; none uses the agent's default.
    pub effort: Option<String>,
    /// Paired phone identifier when started from a phone; empty on this computer.
    pub device: String,
    /// Display name of the paired phone; empty on this computer.
    pub paired_name: String,
    /// Caller-supplied idempotency token so retries do not start two sessions; empty when unused.
    pub client_id: String,
}

impl StartSession {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(StartSession {
    with_agent => agent: String,
    with_dir_id => dir_id: String,
    with_folder => folder: String,
    with_text => text: String,
    with_permission_mode => permission_mode: Option<PermissionMode>,
    with_effort => effort: Option<String>,
    with_device => device: String,
    with_paired_name => paired_name: String,
    with_client_id => client_id: String,
});

/// What became of a [`Control::start_session`] request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct StartedSession {
    /// Whether the session launch was accepted.
    pub accepted: bool,
    /// [`crate::Session::agent`] of the new session; empty when refused.
    pub agent: String,
    /// [`crate::Session::id`] of the new session; empty when refused or not yet assigned.
    pub id: String,
    /// Whether launch is still in progress for the same [`StartSession::client_id`].
    pub pending: bool,
    /// Standard refusal reason, when refused.
    pub no: Option<No>,
    /// Provider-specific refusal code, when refused.
    pub error_code: Option<String>,
    /// Human-readable refusal detail; empty when accepted.
    pub message: String,
    /// Milliseconds to wait before retrying after a rate limit.
    pub retry_after_ms: Option<u64>,
}

impl StartedSession {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(StartedSession {
    with_accepted => accepted: bool,
    with_agent => agent: String,
    with_id => id: String,
    with_pending => pending: bool,
    with_no => no: Option<No>,
    with_error_code => error_code: Option<String>,
    with_message => message: String,
    with_retry_after_ms => retry_after_ms: Option<u64>,
});

service! {
    /// Talking to sessions and marking them.
    pub trait Control as ControlV1 = "agents.control/v1" {
        /// What can be done to a session now.
        async fn can(Key) -> Can;
        /// Say something to a session and press Enter.
        async fn send(Say) -> Outcome, within 600;
        /// Stop the turn at hand, as pressing Escape in its terminal does.
        async fn interrupt(Key) -> Outcome;
        /// What new sessions can be started now.
        async fn new_session_options(NewSessionAsk) -> NewSessionOptions;
        /// Start a new session with its first prompt.
        async fn start_session(StartSession) -> StartedSession, within 60;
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
    options: NewSessionOptions,
    started: StartedSession,
    said: Vec<Say>,
    stopped: Vec<Key>,
    options_asked: Vec<NewSessionAsk>,
    started_sessions: Vec<StartSession>,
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

    /// What [`Control::new_session_options`] answers from here on.
    pub fn set_new_session_options(&self, options: NewSessionOptions) {
        self.lock().options = options;
    }

    /// What [`Control::start_session`] answers from here on.
    pub fn answer_start_session(&self, started: StartedSession) {
        self.lock().started = started;
    }

    /// Every message asked to be sent.
    pub fn said(&self) -> Vec<Say> {
        self.lock().said.clone()
    }

    /// Every turn asked to be stopped.
    pub fn stopped(&self) -> Vec<Key> {
        self.lock().stopped.clone()
    }

    /// Every [`Control::new_session_options`] query asked so far.
    pub fn options_asked(&self) -> Vec<NewSessionAsk> {
        self.lock().options_asked.clone()
    }

    /// Every new session asked to be started so far.
    pub fn started_sessions(&self) -> Vec<StartSession> {
        self.lock().started_sessions.clone()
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

    fn new_session_options(
        &self,
        _caller: Caller,
        request: NewSessionAsk,
    ) -> BoxFuture<'_, Result<NewSessionOptions, Failure>> {
        let mut held = self.lock();
        held.options_asked.push(request);
        let options = held.options.clone();
        Box::pin(async move { Ok(options) })
    }

    fn start_session(
        &self,
        _caller: Caller,
        request: StartSession,
    ) -> BoxFuture<'_, Result<StartedSession, Failure>> {
        let mut held = self.lock();
        held.started_sessions.push(request);
        let started = held.started.clone();
        Box::pin(async move { Ok(started) })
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
