//! `agents.harness/v1`: how the plugin of an agent hands its sessions over. The AI sessions plugin
//! provides it.
//!
//! Such a plugin draws nothing itself. It writes `part_of = "@fuyu/agents"` in its manifest, says
//! with [`HarnessV1::describe`] which agents it brings and how their hooks stand, and hands over
//! the sessions and the requests that wait. The AI sessions plugin lists them, shows the cards and
//! sends back what the user chose with [`HarnessV1::decide`] and [`HarnessV1::setup`].
//!
//! Hand everything over at start, whenever it changes, and again on [`HarnessV1::wanted`].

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

/// One agent a plugin brings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Joined {
    /// [`Session::agent`].
    pub agent: String,
    /// What people call it, such as `Claude Code`.
    pub name: String,
}

impl Joined {
    pub const fn new(agent: String, name: String) -> Self {
        Self { agent, name }
    }
}

/// How the hooks in the agent's own configuration stand.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Hooks {
    /// Not looked at yet.
    #[default]
    Unknown,
    /// This agent needs none: the plugin gets its sessions another way.
    Unneeded,
    /// None are there.
    Missing,
    /// All are there.
    Ours,
    /// Some are missing or out of date.
    Partial,
    /// The older Fuyu has them.
    Old,
    /// The configuration cannot be understood, so it is left alone.
    Broken,
    /// The configuration cannot be read.
    Refused,
}

/// What the plugin of an agent says about itself.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct About {
    /// The agents it brings.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub agents: Vec<Joined>,
    /// How their hooks stand.
    pub hooks: Hooks,
    /// It is writing the configuration just now.
    pub busy: bool,
    /// Another plugin takes these hooks, so nothing arrives here.
    pub taken: bool,
    /// What the user should know now, in their language; empty when there is nothing.
    pub note: String,
    /// What went wrong last, in the user's language; empty when nothing did.
    pub trouble: String,
}

impl About {
    pub fn new(agents: Vec<Joined>) -> Self {
        Self { agents, ..Self::default() }
    }
}

fuyu_api::setters!(About {
    with_hooks => hooks: Hooks,
    with_busy => busy: bool,
    with_taken => taken: bool,
    with_note => note: String,
    with_trouble => trouble: String,
});

/// What the user wants done about the hooks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Wish {
    /// Look again how they stand.
    #[default]
    Check,
    /// Write them, repair them, or take them over from the older Fuyu.
    Install,
    /// Take them out.
    Uninstall,
    #[serde(other)]
    Unknown,
}

/// A [`Wish`] for the plugin of one agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Setup {
    /// The first of [`About::agents`] of the plugin it is for; empty is every plugin.
    pub agent: String,
    /// What to do.
    pub wish: Wish,
}

impl Setup {
    pub const fn new(agent: String, wish: Wish) -> Self {
        Self { agent, wish }
    }

    /// Whether the plugin whose first agent this is is meant.
    pub fn is_for(&self, agent: &str) -> bool {
        self.agent.is_empty() || self.agent == agent
    }
}

/// What holds for the plugin of every agent.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Rules {
    /// Requests are answered on the island. When this is off, give each back to the agent at once
    /// and hand over none.
    pub approve: bool,
}

impl Rules {
    pub const fn new(approve: bool) -> Self {
        Self { approve }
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
        /// The agents of the calling plugin and how their hooks stand. It replaces what that plugin
        /// said before.
        async fn describe(About) -> ();
        /// Answer this request. The plugin that holds it gives the answer to the agent and then
        /// calls [`HarnessV1::answered`]; the others do nothing.
        event decide -> Decide;
        /// The user wants something done about the hooks of a plugin; see [`Setup::is_for`].
        event setup -> Setup;
        /// What holds now for the plugin of every agent. Until it comes, keep the requests.
        state rules -> Rules;
        /// The AI sessions plugin may not have your list: put all your sessions again. Sent when
        /// it starts, and after it dropped the list of a plugin.
        event wanted -> ();
    }
}
