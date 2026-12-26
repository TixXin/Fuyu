//! `translator.engines/v1`: how other plugins add a service that translates. The AI services plugin
//! provides it, so an added engine shows up in the settings and answers `translator/v1` like a
//! built-in one.
//!
//! 1. When your plugin starts, watch [`TranslatorEnginesV1::wanted`] and
//!    [`TranslatorEnginesV1::dropped`], then [`put`](TranslatorEngines::put) your engine.
//! 2. When `wanted` names your engine, [`take`](TranslatorEngines::take) the job; every plugin
//!    hears the event, but only you can read the text.
//! 3. Give the result with [`answer`](TranslatorEngines::answer).

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use crate::translator::{Name, Task};

/// The service name.
pub const SERVICE: &str = "translator.engines/v1";
/// The longest id of an engine.
pub const MAX_ID: usize = 63;
/// The most engines all plugins together can add.
pub const MAX_ENGINES: usize = 32;
/// How long a job waits to be taken, in milliseconds.
pub const TAKE_WITHIN_MS: u64 = 10_000;

/// An engine of the calling plugin. It replaces what was given before under the same id.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Engine {
    /// A lower case letter, then lower case letters, digits, `.`, `_` and `-`, at most 63. An id
    /// that is built in or belongs to another plugin answers [`crate::codes::ENGINE_TAKEN`].
    pub id: String,
    /// What to call it; the id when empty.
    #[serde(default)]
    pub name: Name,
    /// It has what it needs, such as a key. Put the engine again when this changes.
    #[serde(default)]
    pub ready: bool,
    /// It takes [`Work::Rewrite`] too.
    #[serde(default)]
    pub rewrites: bool,
    /// The model used when the user named none.
    pub model: Option<String>,
}

impl Engine {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(Engine {
    with_id => id: String,
    with_name => name: Name,
    with_ready => ready: bool,
    with_rewrites => rewrites: bool,
    with_model => model: Option<String>,
});

/// One engine of the calling plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// Its id.
    pub id: String,
}

impl Id {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// A job waits for an engine.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Wanted {
    /// The number of the job.
    pub job: u64,
    /// The engine that should do it.
    pub engine: String,
}

impl Wanted {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Wanted { with_job => job: u64, with_engine => engine: String });

/// One job.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Job {
    /// Its number.
    pub job: u64,
}

impl Job {
    pub const fn new(job: u64) -> Self {
        Self { job }
    }
}

/// What a job asks for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
#[non_exhaustive]
pub enum Work {
    /// Translate.
    #[non_exhaustive]
    Translate {
        /// The text.
        text: String,
        /// As in [`crate::translator::Translate::direction`]. With `auto` the engine tells the
        /// language itself; a text that mixes Chinese with other languages comes as several jobs.
        direction: String,
    },
    /// Rewrite.
    #[non_exhaustive]
    Rewrite {
        /// The text.
        text: String,
        /// What to do with it.
        task: Task,
        /// The instruction of [`Task::Custom`].
        prompt: Option<String>,
    },
    #[serde(other)]
    Unknown,
}

impl Work {
    pub fn translate(text: String, direction: String) -> Self {
        Self::Translate { text, direction }
    }

    pub fn rewrite(text: String, task: Task, prompt: Option<String>) -> Self {
        Self::Rewrite { text, task, prompt }
    }
}

/// A job that was taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Taken {
    /// The engine that should do it.
    pub engine: String,
    /// The model the user named, or the engine's own.
    #[serde(default)]
    pub model: Option<String>,
    /// What to do.
    pub work: Work,
}

impl Taken {
    pub fn new(engine: String, work: Work) -> Self {
        Self { engine, work, model: None }
    }
}

fuyu_api::setters!(Taken { with_model => model: Option<String> });

/// The result of a job.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Answer {
    /// The number of the job.
    pub job: u64,
    /// The result. Absent when it could not be done.
    pub text: Option<String>,
    /// Why not, for the user to read.
    pub problem: Option<String>,
}

impl Answer {
    pub fn new(job: u64) -> Self {
        Self { job, ..Self::default() }
    }
}

fuyu_api::setters!(Answer { with_text => text: Option<String>, with_problem => problem: Option<String> });

service! {
    /// Services that translate, added by plugins.
    pub trait TranslatorEngines as TranslatorEnginesV1 = "translator.engines/v1" {
        /// Add or replace an engine.
        async fn put(Engine) -> ();
        /// Take an engine away; whether there was one.
        async fn remove(Id) -> bool;
        /// Read a job of one of your engines, within [`TAKE_WITHIN_MS`] of hearing of it.
        async fn take(Job) -> Taken;
        /// Give the result; whether anybody still waited for it.
        async fn answer(Answer) -> bool;
        /// A job waits.
        event wanted -> Wanted;
        /// Nobody waits for this job any more: stop working on it.
        event dropped -> Job;
    }
}
