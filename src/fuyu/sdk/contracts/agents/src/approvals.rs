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
pub enum Kind {
    /// To use a tool.
    #[default]
    Tool,
    /// To go ahead with a plan.
    Plan,
    /// Questions to answer.
    Question,
}

/// One option of a question.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Choice {
    /// What it is called.
    pub label: String,
    /// What it means.
    pub description: String,
}

/// One question of a request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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

/// One request that waits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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
}

/// How far the caller may go through here.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Grant {
    /// Nothing.
    #[default]
    None,
    /// Refuse.
    Deny,
    /// Also allow once, when the main program finds that a ticked phone asked for it.
    Allow,
    /// Also answer questions and allow from here on.
    Always,
}

/// An answer.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    /// Allow this one.
    Allow,
    /// Allow it and the like from here on.
    Always,
    /// Refuse.
    #[default]
    Deny,
    /// The answers to the questions.
    Answers,
}

/// The answer to one request.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Decide {
    /// [`Approval::id`].
    pub id: String,
    /// [`Approval::digest`].
    pub digest: String,
    /// The answer.
    pub verdict: Verdict,
    /// Why it is refused, told to the agent.
    pub message: String,
    /// Question to answer.
    pub answers: BTreeMap<String, String>,
    /// The plugin this decision started with, to be shown only. The provider fills it in from the
    /// call; what the caller puts here is dropped.
    pub origin: String,
    /// The phone that allowed it, by the name the main program gave, to be shown only. Empty for
    /// everything else; what the caller puts here is dropped.
    pub phone: String,
}

/// Why a request is gone.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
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
}

/// A request that is gone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Closed {
    /// [`Approval::id`].
    pub id: String,
    /// Why.
    pub reason: Reason,
    /// The answer, when it went through here.
    pub verdict: Option<Verdict>,
}

service! {
    /// Requests of the agents that wait for an answer.
    pub trait Approvals as ApprovalsV1 = "agents.approvals/v1" {
        /// All that wait, the oldest first.
        async fn list(()) -> Vec<Approval>;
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
