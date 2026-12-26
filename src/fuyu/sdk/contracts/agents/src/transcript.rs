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
pub enum Who {
    /// What the user asked.
    #[default]
    User,
    /// What the agent answered.
    Agent,
}

/// One thing said.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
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

/// Which page of which session.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Ask {
    /// [`crate::Session::agent`].
    pub agent: String,
    /// [`crate::Session::id`].
    pub id: String,
    /// 0 for the newest page; else [`Page::before`] of the page after the one wanted, or the
    /// [`Entry::pos`] of any entry to get what is older than it.
    pub before: u64,
}

/// Why there is nothing to read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Missing {
    /// No such session is known.
    Unknown,
    /// The record of this agent cannot be read, or the agent did not say where it is.
    Unreadable,
    /// The file is not there.
    Gone,
}

/// A stretch of a conversation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Page {
    /// The oldest first.
    pub entries: Vec<Entry>,
    /// Pass it as [`Ask::before`] for what is older; 0 when this page begins the record.
    pub before: u64,
    /// Set when the record cannot be shown.
    pub missing: Option<Missing>,
}

service! {
    /// What the sessions said.
    pub trait Transcripts as TranscriptV1 = "agents.transcript/v1" {
        /// A page of one session.
        async fn page(Ask) -> Page;
    }
}

/// For tests of plugins that show conversations: it answers the pages the test set.
#[derive(Default)]
pub struct FakeTranscripts {
    held: Mutex<BTreeMap<(Key, u64), Page>>,
    asked: Mutex<Vec<Ask>>,
}

impl FakeTranscripts {
    /// The page answered for this session and cursor; others are [`Missing::Unknown`].
    pub fn set(&self, session: Key, before: u64, page: Page) {
        lock(&self.held).insert((session, before), page);
    }

    /// Every page asked for so far.
    pub fn asked(&self) -> Vec<Ask> {
        lock(&self.asked).clone()
    }
}

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> {
    held.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Transcripts for FakeTranscripts {
    fn page(&self, _caller: Caller, request: Ask) -> BoxFuture<'_, Result<Page, Failure>> {
        lock(&self.asked).push(request.clone());
        let session = Key { agent: request.agent, id: request.id };
        let found = lock(&self.held).get(&(session, request.before)).cloned();
        let page = found.unwrap_or_else(|| Page { missing: Some(Missing::Unknown), ..Page::default() });
        Box::pin(async move { Ok(page) })
    }
}
