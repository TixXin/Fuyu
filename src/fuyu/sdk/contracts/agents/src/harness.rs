//! `agents.harness/v1`: how the plugin of an agent hands its sessions over. The AI sessions plugin
//! provides it.
//!
//! Hand them over at start, whenever they change, and again on [`HarnessV1::wanted`].

use fuyu_api::service;
use serde::{Deserialize, Serialize};

use crate::{
    Session,
    agents::Key,
    approvals::{Approval, Decide},
};

/// The service name.
pub const SERVICE: &str = "agents.harness/v1";

/// What became of a [`HarnessV1::decide`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Answered {
    /// The request.
    pub id: String,
    /// Why the agent did not get the answer, as [`crate::approvals::code`]; none when it did.
    pub failure: Option<String>,
}

impl Answered {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(Answered { with_failure => failure: Option<String> });

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Put {
    pub sessions: Vec<Session>,
}

impl Put {
    pub const fn new(sessions: Vec<Session>) -> Self {
        Self { sessions }
    }
}

impl From<Vec<Session>> for Put {
    fn from(sessions: Vec<Session>) -> Self {
        Self { sessions }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Seen {
    pub keys: Vec<Key>,
}

impl Seen {
    pub const fn new(keys: Vec<Key>) -> Self {
        Self { keys }
    }
}

impl From<Vec<Key>> for Seen {
    fn from(keys: Vec<Key>) -> Self {
        Self { keys }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Approvals {
    pub approvals: Vec<Approval>,
}

impl Approvals {
    pub const fn new(approvals: Vec<Approval>) -> Self {
        Self { approvals }
    }
}

impl From<Vec<Approval>> for Approvals {
    fn from(approvals: Vec<Approval>) -> Self {
        Self { approvals }
    }
}

service! {
    /// Where the plugin of an agent tells about its sessions.
    pub trait Harness as HarnessV1 = "agents.harness/v1" {
        /// All sessions of the calling plugin. It replaces what that plugin gave before.
        async fn put(Put) -> ();
        /// The user has seen what these sessions last said or asked without going through
        /// `agents/v1`, for instance at their terminal. Only sessions the calling plugin put count.
        async fn seen(Seen) -> ();
        /// Every request of the calling plugin that waits for an answer. It replaces what that
        /// plugin gave before.
        async fn approvals(Approvals) -> ();
        /// The result of a [`HarnessV1::decide`], from the plugin that holds the request.
        async fn answered(Answered) -> ();
        /// Answer this request. The plugin that holds it gives the answer to the agent and then
        /// calls [`HarnessV1::answered`]; the others do nothing.
        event decide -> Decide;
        /// The AI sessions plugin may not have your list: put all your sessions again. Sent when
        /// it starts, and after it dropped the list of a plugin.
        event wanted -> ();
    }
}
