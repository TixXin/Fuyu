//! `agents.transcript/v1`: what a session said, a page at a time. The AI sessions plugin provides
//! it.
//!
//! The newest page comes first: ask with `before` 0, then pass the `before` of the answer for the
//! page older than it. A record is read in pieces from its end, never as a whole.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

use crate::agents::Key;

/// The service name.
pub const SERVICE: &str = "agents.transcript/v1";

/// Whose words an entry holds.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Who {
    /// What the user asked.
    #[default]
    User,
    /// What the agent answered.
    Agent,
    /// No such session is known, or the reason is newer than this plugin.
    #[serde(other)]
    Unknown,
}

/// One thing said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Entry {
    /// Where it lies in the record: above 0, larger the newer, and the same on every page and
    /// after the record has grown. As [`Ask::before`] it asks for what is older than this entry.
    pub pos: u64,
    /// Who said it.
    pub who: Who,
    /// The words, as Markdown; what the agent's program adds for itself is left out.
    pub text: String,
    /// When its turn began; 0 when the record does not say.
    pub at_ms: u64,
    /// It was longer and is cut off.
    pub cut: bool,
}

impl Entry {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Entry {
    with_pos => pos: u64,
    with_who => who: Who,
    with_text => text: String,
    with_at_ms => at_ms: u64,
    with_cut => cut: bool,
});

/// Which page of which session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ask {
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`crate::Session::id`].
    pub id: String,
    /// 0 for the newest page; else [`Page::before`] of the page after the one wanted, or the
    /// [`Entry::pos`] of any entry to get what is older than it.
    pub before: u64,
}

impl Ask {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Ask { with_agent => agent: String, with_id => id: String, with_before => before: u64 });

/// Why there is nothing to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Missing {
    /// The record of this agent cannot be read, or the agent did not say where it is.
    Unreadable,
    /// The file is not there.
    Gone,
    #[serde(other)]
    Unknown,
}

/// A stretch of a conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Page {
    /// The oldest first.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub entries: Vec<Entry>,
    /// Pass it as [`Ask::before`] for what is older; 0 when this page begins the record.
    pub before: u64,
    /// Set when the record cannot be shown.
    pub missing: Option<Missing>,
}

impl Page {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Page {
    with_entries => entries: Vec<Entry>,
    with_before => before: u64,
    with_missing => missing: Option<Missing>,
});

/// Which tool output of which session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct ToolAsk {
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`crate::Session::id`].
    pub id: String,
    /// The id of the tool call in the record.
    pub call_id: String,
    /// The most UTF-8 bytes of output to return; 0 for the provider's default limit.
    pub max_bytes: u32,
}

impl ToolAsk {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(ToolAsk {
    with_agent => agent: String,
    with_id => id: String,
    with_call_id => call_id: String,
    with_max_bytes => max_bytes: u32,
});

/// The full or bounded output of one tool call.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct ToolOutput {
    /// Whether this tool call was found in the record.
    pub found: bool,
    /// The output text, with secrets masked.
    pub output: String,
    /// The total UTF-8 byte length before cutting.
    pub total_bytes: u64,
    /// Whether [`ToolOutput::output`] was cut to fit the byte limit.
    pub cut: bool,
    /// Set when the session or its record cannot be read.
    pub missing: Option<Missing>,
}

impl ToolOutput {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(ToolOutput {
    with_found => found: bool,
    with_output => output: String,
    with_total_bytes => total_bytes: u64,
    with_cut => cut: bool,
    with_missing => missing: Option<Missing>,
});

/// Where a live reply stream stands.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Phase {
    /// More words of this turn are arriving.
    #[default]
    Delta,
    /// The streamed turn finished.
    Done,
    /// The streamed turn stopped before finishing.
    Abort,
    #[serde(other)]
    Unknown,
}

/// One live piece of an in-flight agent turn.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Piece {
    /// Identifies this streamed turn; a new turn uses a new id.
    pub stream_id: String,
    /// Monotonically increasing sequence number within [`Piece::stream_id`], starting at 1.
    pub seq: u64,
    /// Whether this piece adds words, finishes the stream, or aborts it.
    pub phase: Phase,
    /// Answer Markdown to append, or to replace with when [`Piece::replace`] is true.
    pub text: String,
    /// Thinking Markdown to append, or to replace with when [`Piece::replace`] is true.
    pub thinking: String,
    /// Replace what was streamed for this turn so far instead of appending.
    pub replace: bool,
}

impl Piece {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Piece {
    with_stream_id => stream_id: String,
    with_seq => seq: u64,
    with_phase => phase: Phase,
    with_text => text: String,
    with_thinking => thinking: String,
    with_replace => replace: bool,
});

service! {
    /// What the sessions said.
    pub trait Transcripts as TranscriptV1 = "agents.transcript/v1" {
        /// A page of one session.
        async fn page(Ask) -> Page;
        /// The output of one tool call in a session.
        async fn tool_output(ToolAsk) -> ToolOutput;
        /// A finished entry added to the session record.
        event appended(Key) -> Entry;
        /// A live piece of an in-flight reply or thinking block.
        event stream(Key) -> Piece;
    }
}

/// For tests of plugins that show conversations: it answers the pages and tool outputs the test set.
#[derive(Default)]
pub struct FakeTranscripts {
    held: Mutex<BTreeMap<(Key, u64), Page>>,
    tools: Mutex<BTreeMap<(Key, String), ToolOutput>>,
    asked: Mutex<Vec<Ask>>,
    tool_asked: Mutex<Vec<ToolAsk>>,
}

impl FakeTranscripts {
    /// The page answered for this session and cursor; others are [`Missing::Unknown`].
    pub fn set(&self, session: Key, before: u64, page: Page) {
        lock(&self.held).insert((session, before), page);
    }

    /// The output answered for this session and tool call.
    pub fn set_tool_output(&self, session: Key, call_id: String, output: ToolOutput) {
        lock(&self.tools).insert((session, call_id), output);
    }

    /// Every page asked for so far.
    pub fn asked(&self) -> Vec<Ask> {
        lock(&self.asked).clone()
    }

    /// Every tool output asked for so far.
    pub fn tool_asked(&self) -> Vec<ToolAsk> {
        lock(&self.tool_asked).clone()
    }
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

fn cut_utf8(text: &mut String, limit: usize) -> bool {
    if limit == 0 || text.len() <= limit {
        return false;
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text.truncate(end);
    true
}

impl Transcripts for FakeTranscripts {
    fn page(&self, _caller: Caller, request: Ask) -> BoxFuture<'_, Result<Page, Failure>> {
        lock(&self.asked).push(request.clone());
        let session = Key { agent: request.agent, id: request.id };
        let found = lock(&self.held).get(&(session, request.before)).cloned();
        let page = found.unwrap_or_else(|| Page { missing: Some(Missing::Unknown), ..Page::default() });
        Box::pin(async move { Ok(page) })
    }

    fn tool_output(&self, _caller: Caller, request: ToolAsk) -> BoxFuture<'_, Result<ToolOutput, Failure>> {
        lock(&self.tool_asked).push(request.clone());
        let session = Key { agent: request.agent, id: request.id };
        let found = lock(&self.tools).get(&(session.clone(), request.call_id)).cloned();
        let answer = match found {
            Some(mut output) => {
                if output.total_bytes == 0 {
                    output.total_bytes = output.output.len() as u64;
                }
                if cut_utf8(&mut output.output, request.max_bytes as usize) {
                    output.cut = true;
                }
                output
            }
            None => {
                let known = lock(&self.held).keys().any(|(key, _)| *key == session);
                let known = known || lock(&self.tools).keys().any(|(key, _)| *key == session);
                let missing = (!known).then_some(Missing::Unknown);
                ToolOutput { missing, ..ToolOutput::default() }
            }
        };
        Box::pin(async move { Ok(answer) })
    }
}
