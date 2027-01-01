//! Data shared by the plugins about AI agents.

pub mod agents;
pub mod approvals;
pub mod control;
pub mod harness;
pub mod jump;
pub mod transcript;

use serde::{Deserialize, Serialize};

pub mod keep_awake;

/// What a session is doing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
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
    #[serde(untagged)]
    Unknown(String),
}

/// One conversation of an agent.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Session {
    /// The user turned off this agent's notice about a finished or failed turn.
    pub quiet_done: bool,
    /// The user turned off this agent's notice about a turn that waits for them.
    pub quiet_waiting: bool,
    /// The agent's plugin is showing its own card for this session.
    pub carded: bool,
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
    /// When the turn at hand began; 0 when not known. An archived session comes back once this
    /// moves past the turn it was archived in.
    pub turn_ms: u64,
    /// The latest prompt, shortened; empty when not known.
    pub last_prompt: String,
    /// The first line of the answer that ended the latest turn, shortened; empty while a turn
    /// runs or when not known.
    pub last_reply: String,
    /// The AI sessions plugin lists it: not archived, not left out by its settings, recent enough
    /// and within the count it shows. That plugin fills this in `agents/v1`; what is handed over
    /// with [`harness::Harness::put`] is ignored.
    pub listed: bool,
    /// It asks, failed or finished, and the user has not looked at it yet. Filled like
    /// [`Session::listed`].
    pub unseen: bool,
    /// The file the agent records the conversation in; empty when not known.
    pub record: String,
    /// The user put it away. Filled like [`Session::listed`].
    pub archived: bool,
    /// The user keeps it at the top. Filled like [`Session::listed`].
    pub pinned: bool,
    /// The [`Session::id`] of the conversation of the same agent that started this one, such as a
    /// subagent or a side conversation of the desktop app; empty when it stands on its own. The
    /// AI sessions plugin lists such a one right after its parent.
    pub parent_id: String,
    /// The last turn ended with the `↩` reply marker: the next step is the user's.
    pub your_turn: bool,
    /// How the latest answer ends, at most 200 letters, for finding its window; empty when not
    /// known.
    pub reply_end: String,
    /// What people call the agent, such as `Claude Code`. Filled like [`Session::listed`].
    pub agent_name: String,
    /// Short facts to show beside it, such as its model.
    pub facts: Vec<String>,
    /// The tokens its context holds; 0 when not known.
    pub context_used: u64,
    /// The tokens its context has room for; 0 when not known.
    pub context_window: u64,
    /// How many tokens a second its latest answers came at; 0 when not known.
    pub speed: u32,
    /// The programs the agent's desktop app runs as; see [`jump::Goto::apps`].
    pub apps: Vec<String>,
}

impl Session {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(Session {
    with_quiet_done => quiet_done: bool,
    with_quiet_waiting => quiet_waiting: bool,
    with_carded => carded: bool,
    with_title => title: String,
    with_folder => folder: String,
    with_status => status: Status,
    with_detail => detail: String,
    with_started_ms => started_ms: u64,
    with_updated_ms => updated_ms: u64,
    with_ended => ended: bool,
    with_agent => agent: String,
    with_host => host: jump::Host,
    with_remote => remote: bool,
    with_link => link: String,
    with_stale => stale: bool,
    with_turn_ms => turn_ms: u64,
    with_last_prompt => last_prompt: String,
    with_last_reply => last_reply: String,
    with_listed => listed: bool,
    with_unseen => unseen: bool,
    with_record => record: String,
    with_archived => archived: bool,
    with_pinned => pinned: bool,
    with_parent_id => parent_id: String,
    with_your_turn => your_turn: bool,
    with_reply_end => reply_end: String,
    with_agent_name => agent_name: String,
    with_facts => facts: Vec<String>,
    with_context_used => context_used: u64,
    with_context_window => context_window: u64,
    with_speed => speed: u32,
    with_apps => apps: Vec<String>,
});
