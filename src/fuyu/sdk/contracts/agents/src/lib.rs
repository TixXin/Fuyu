//! Data shared by the plugins about AI agents.

pub mod agents;
pub mod harness;
pub mod jump;

use serde::{Deserialize, Serialize};

pub mod keep_awake;

/// What a session is doing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Status {
    /// Open and waiting for the first prompt.
    #[default]
    Idle,
    /// The agent is at work.
    Working,
    /// The user has to answer or allow something.
    Waiting,
    /// The last turn finished.
    Done,
    /// The last turn ended with an error.
    Failed,
}

/// One conversation of an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Session {
    /// The agent's own id of the conversation.
    pub id: String,
    /// The first prompt, shortened; empty before there is one.
    pub title: String,
    /// The folder the agent works in.
    pub folder: String,
    /// What it is doing.
    pub status: Status,
    /// What it did last, such as a tool and its command.
    pub detail: String,
    /// When it was first heard of.
    pub started_ms: u64,
    /// When it was last heard of.
    pub updated_ms: u64,
    /// The agent closed it.
    pub ended: bool,
    /// Which agent it is of, as hooks name it, such as `claudeCode`.
    pub agent: String,
    /// Where it runs, for going to its window.
    pub host: jump::Host,
    /// It runs on another computer.
    pub remote: bool,
    /// The address that opens this very conversation in its desktop app; empty when there is none.
    pub link: String,
    /// It has waited so long that it no longer counts as at work, though [`Status`] still says
    /// what it waits for. The plugin that hands the session over decides.
    pub stale: bool,
}
