//! `agents.approvals/v1`: the approvals and questions the agents wait for, for a phone to see and
//! answer. The AI sessions plugin provides it; the cards stay with the plugin of each agent.
//!
//! The main program checks every answer. What came through here can refuse, and it can allow one
//! request once after a tap on a paired phone the person ticked at the computer. Any other allow
//! fails with `not-user`.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "agents.approvals/v1";

/// Failure codes of `decide`; the ones of `relay.respond` pass through.
pub mod code {
    /// No request of this id is waiting.
    pub const UNKNOWN: &str = "unknown";
    /// The content is not what the digest was made of.
    pub const CHANGED: &str = "changed";
    /// Somebody else is answering it, or it was answered already.
    pub const SETTLED: &str = "settled";
    /// The main program does not take this allow from here.
    pub const NOT_USER: &str = "not-user";
    /// This caller, or this kind of request, cannot be answered like that.
    pub const UNSUPPORTED: &str = "unsupported";
}

/// What a request is about.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// To use a tool.
    #[default]
    Tool,
    /// To go ahead with a plan.
    Plan,
    /// Questions to answer.
    Question,
    #[serde(other)]
    Unknown,
}

/// One option of a question.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Choice {
    /// What it is called.
    pub label: String,
    /// What it means.
    pub description: String,
}

impl Choice {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Choice { with_label => label: String, with_description => description: String });

/// One question of a request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Question {
    /// The question; [`Decide::answers`] is keyed by it.
    pub question: String,
    /// A short heading.
    pub header: String,
    /// More than one option may be taken.
    pub multi: bool,
    /// Words of one's own may be typed.
    pub custom: bool,
    /// The options.
    pub options: Vec<Choice>,
}

impl Question {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Question {
    with_question => question: String,
    with_header => header: String,
    with_multi => multi: bool,
    with_custom => custom: bool,
    with_options => options: Vec<Choice>,
});

/// One request that waits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Approval {
    /// The request.
    pub id: String,
    /// Of its content; send it back with the answer.
    pub digest: String,
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`crate::Session::id`].
    pub session: String,
    /// Where the agent runs.
    pub folder: String,
    /// The other computer it runs on; empty for this one.
    pub host: String,
    /// What it is about.
    pub kind: Kind,
    /// The tool.
    pub tool: String,
    /// The input of the tool, as JSON.
    pub input: String,
    /// When it came.
    pub at_ms: u64,
    /// After this the agent asks at its terminal.
    pub deadline_ms: u64,
    /// The whole input is here, so that it can be answered from elsewhere.
    pub can_decide: bool,
    /// For [`Kind::Question`].
    pub questions: Vec<Question>,
    /// What [`Verdict::Always`] would allow from here on; empty when it is not offered.
    pub always: Vec<String>,
    /// Why the agent asks, in its own words.
    pub reason: String,
    /// [`Verdict::AcceptEdits`] is offered too.
    pub accept_edits: bool,
    /// The plugin that holds it shows a card of its own, so nobody else should.
    pub own_card: bool,
}

impl Approval {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Approval {
    with_id => id: String,
    with_digest => digest: String,
    with_agent => agent: String,
    with_session => session: String,
    with_folder => folder: String,
    with_host => host: String,
    with_kind => kind: Kind,
    with_tool => tool: String,
    with_input => input: String,
    with_at_ms => at_ms: u64,
    with_deadline_ms => deadline_ms: u64,
    with_can_decide => can_decide: bool,
    with_questions => questions: Vec<Question>,
    with_always => always: Vec<String>,
    with_reason => reason: String,
    with_accept_edits => accept_edits: bool,
    with_own_card => own_card: bool,
});

/// How far the caller may go through here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Grant {
    /// Nothing.
    #[default]
    None = 1,
    /// Refuse.
    Deny,
    /// Also allow once, when the main program finds that a ticked phone asked for it.
    Allow,
    /// Also answer questions and allow from here on.
    Always,
    #[serde(other)]
    Unknown = 0,
}

/// An answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Verdict {
    /// Allow this one.
    Allow,
    /// Allow it and the like from here on.
    Always,
    /// Go ahead with the plan and accept its edits.
    AcceptEdits,
    /// Refuse.
    #[default]
    Deny,
    /// The answers to the questions.
    Answers,
    /// Leave it to the terminal.
    HandBack,
    #[serde(other)]
    Unknown,
}

/// The answer to one request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Decide {
    /// [`Approval::id`].
    pub id: String,
    /// [`Approval::digest`].
    pub digest: String,
    /// The answer.
    pub verdict: Verdict,
    /// Why it is refused, told to the agent.
    #[serde(default)]
    pub message: String,
    /// Question to answer.
    #[serde(default)]
    pub answers: BTreeMap<String, String>,
    /// The plugin this decision started with, to be shown only. The provider fills it in from the
    /// call; what the caller puts here is dropped.
    #[serde(default)]
    pub origin: String,
    /// The phone that allowed it, by the name the main program gave, to be shown only. Empty for
    /// everything else; what the caller puts here is dropped.
    #[serde(default)]
    pub phone: String,
}

impl Decide {
    pub fn new(id: String, digest: String, verdict: Verdict) -> Self {
        Self { id, digest, verdict, ..Self::default() }
    }
}

fuyu_api::setters!(Decide {
    with_digest => digest: String,
    with_verdict => verdict: Verdict,
    with_message => message: String,
    with_answers => answers: BTreeMap<String, String>,
    with_origin => origin: String,
    with_phone => phone: String,
});

/// Why a request is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Reason {
    /// It was answered through here.
    Decided,
    /// The time to answer ran out.
    Timeout,
    /// The hook went away.
    #[default]
    Disconnected,
    /// It was left to the terminal.
    HandedBack,
    /// It was answered somewhere else.
    AnsweredElsewhere,
    #[serde(other)]
    Unknown,
}

/// A request that is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Closed {
    /// [`Approval::id`].
    pub id: String,
    /// Why.
    pub reason: Reason,
    /// The answer, when it went through here.
    pub verdict: Option<Verdict>,
}

impl Closed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Closed { with_id => id: String, with_reason => reason: Reason, with_verdict => verdict: Option<Verdict> });

service! {
    /// Requests of the agents that wait for an answer.
    pub trait Approvals as ApprovalsV1 = "agents.approvals/v1" {
        /// All that wait, the oldest first.
        async fn list(()) -> Vec<Approval>, items;
        /// How far the calling plugin may go.
        async fn grant(()) -> Grant;
        /// Answer one. It returns once the agent has the answer, and fails with a [`code`]
        /// otherwise; the request then keeps waiting. Call it only for an answer a person just
        /// gave.
        async fn decide(Decide) -> ();
        /// A request came.
        event arrived -> Approval;
        /// A request is gone.
        event closed -> Closed;
    }
}

/// An approvals service for plugin tests.
#[derive(Default)]
pub struct FakeApprovals {
    held: Mutex<Held>,
}

#[derive(Default)]
struct Held {
    listed: Vec<Approval>,
    grant: Grant,
    refuses: Option<String>,
    decided: Vec<Decide>,
}

impl FakeApprovals {
    /// What `list` answers from here on.
    pub fn set_listed(&self, listed: Vec<Approval>) {
        self.lock().listed = listed;
    }

    /// What `grant` answers from here on.
    pub fn set_grant(&self, grant: Grant) {
        self.lock().grant = grant;
    }

    /// `decide` fails with this code from here on.
    pub fn refuse(&self, code: &str) {
        self.lock().refuses = Some(code.to_owned());
    }

    /// Every decision asked for.
    pub fn decided(&self) -> Vec<Decide> {
        self.lock().decided.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

fn ready<'a, T: Send + 'a>(result: Result<T, Failure>) -> Reply<'a, T> {
    Box::pin(std::future::ready(result))
}

impl Approvals for FakeApprovals {
    fn list(&self, _caller: Caller, (): ()) -> Reply<'_, Vec<Approval>> {
        ready(Ok(self.lock().listed.clone()))
    }

    fn grant(&self, _caller: Caller, (): ()) -> Reply<'_, Grant> {
        ready(Ok(self.lock().grant))
    }

    fn decide(&self, _caller: Caller, decide: Decide) -> Reply<'_, ()> {
        let mut held = self.lock();
        held.decided.push(decide);
        ready(match &held.refuses {
            Some(code) => Err(Failure::new(code, "refused")),
            None => Ok(()),
        })
    }
}
