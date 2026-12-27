//! `todos/v1`: the user's todos, kept by the todos plugin.
//!
//! Dates are `YYYY-MM-DD` in the user's time zone, where a day begins at the hour the user chose in
//! the todos settings. The daily note is not part of this service; it belongs to `notes/v1`.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "todos/v1";

/// How urgent a todo is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Priority {
    /// First.
    High,
    /// Second.
    Medium,
    /// Last.
    Low,
    #[serde(untagged)]
    Unknown(String),
}

/// One todo as it is handed out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Todo {
    /// Stays the same while the todo is carried from day to day.
    pub id: String,
    /// What is to be done. A leading `HH:MM` may be part of it.
    pub title: String,
    /// Ticked off.
    pub completed: bool,
    /// The day it is listed on. For a scheduled todo this is in the future.
    pub date: String,
    /// The project, without `#`.
    pub project: Option<String>,
    /// How urgent.
    pub priority: Option<Priority>,
    /// The time of day it is due, `HH:MM`, whether set on its own or written in front of the title.
    pub time: Option<String>,
    /// The day it has to be done by.
    pub deadline: Option<String>,
    /// A short note.
    pub note: Option<String>,
    /// It comes back after it is completed.
    pub repeats: bool,
    /// Number of subtasks.
    pub subtasks_total: u32,
    /// Number of completed subtasks.
    pub subtasks_done: u32,
    /// Set while the user is working on it, milliseconds since the Unix epoch.
    pub started_at: Option<i64>,
    /// Minutes of focus time counted on it.
    pub focus_minutes: u32,
    /// Who added it through [`Todos::add`].
    pub source: Option<String>,
    /// The adder's own id for it.
    pub external_id: Option<String>,
    /// Belongs to a finished day and cannot be changed.
    pub archived: bool,
}

impl Todo {
    pub fn new(id: String, title: String) -> Self {
        Self { id, title, ..Self::default() }
    }
}

fuyu_api::setters!(Todo {
    with_id => id: String,
    with_completed => completed: bool,
    with_date => date: String,
    with_project => project: Option<String>,
    with_priority => priority: Option<Priority>,
    with_time => time: Option<String>,
    with_deadline => deadline: Option<String>,
    with_note => note: Option<String>,
    with_repeats => repeats: bool,
    with_subtasks_total => subtasks_total: u32,
    with_subtasks_done => subtasks_done: u32,
    with_started_at => started_at: Option<i64>,
    with_focus_minutes => focus_minutes: u32,
    with_source => source: Option<String>,
    with_external_id => external_id: Option<String>,
    with_archived => archived: bool,
});

/// Which todos to list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct List {
    /// The day; none means today.
    pub date: Option<String>,
    /// Only those added by this source.
    pub source: Option<String>,
    /// Only the one with this id of the source; needs `source`.
    pub external_id: Option<String>,
}

impl List {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(List {
    with_date => date: Option<String>,
    with_source => source: Option<String>,
    with_external_id => external_id: Option<String>,
});

/// The todos of one day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listing {
    /// The day that was listed.
    pub date: String,
    /// Today's list in the user's order, or a finished day as it was left.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub todos: Vec<Todo>,
    /// For today, everything scheduled later; for a later day, what is scheduled for it.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub scheduled: Vec<Todo>,
    /// The id of the todo started last, if one is in progress today.
    pub active: Option<String>,
}

impl Listing {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listing {
    with_date => date: String,
    with_todos => todos: Vec<Todo>,
    with_scheduled => scheduled: Vec<Todo>,
    with_active => active: Option<String>,
});

/// One todo.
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

/// A range of days, both ends included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Range {
    /// First day.
    pub from: String,
    /// Last day.
    pub to: String,
}

impl Range {
    pub const fn new(from: String, to: String) -> Self {
        Self { from, to }
    }
}

/// What one day holds.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Day {
    /// The day.
    pub date: String,
    /// Number of todos listed or scheduled on it.
    pub total: u32,
    /// Number of them completed.
    pub completed: u32,
    /// The day is over.
    pub archived: bool,
}

impl Day {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Day {
    with_date => date: String,
    with_total => total: u32,
    with_completed => completed: u32,
    with_archived => archived: bool,
});

/// A new todo. Adding the same `source` and `external_id` again changes the first one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Add {
    /// What is to be done, at most 500 characters.
    pub title: String,
    /// The project.
    pub project: Option<String>,
    /// A short note, at most 1000 characters.
    pub note: Option<String>,
    /// The day it has to be done by.
    pub deadline: Option<String>,
    /// The day to list it on; a later day schedules it. None means today.
    pub date: Option<String>,
    /// The time of day, `HH:MM`.
    pub time: Option<String>,
    /// How urgent.
    pub priority: Option<Priority>,
    /// Who is adding it: lower case letters, digits and `-`, at most 32.
    pub source: Option<String>,
    /// The adder's own id for it, at most 128 characters; needs `source`.
    pub external_id: Option<String>,
}

impl Add {
    pub fn new(title: String) -> Self {
        Self { title, ..Self::default() }
    }
}

fuyu_api::setters!(Add {
    with_project => project: Option<String>,
    with_note => note: Option<String>,
    with_deadline => deadline: Option<String>,
    with_date => date: Option<String>,
    with_time => time: Option<String>,
    with_priority => priority: Option<Priority>,
    with_source => source: Option<String>,
    with_external_id => external_id: Option<String>,
});

/// Changes to one todo. Fields left out stay as they are; an empty string clears a field.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Update {
    /// The todo.
    pub id: String,
    /// A new title.
    pub title: Option<String>,
    /// A new project.
    pub project: Option<String>,
    /// A new note.
    pub note: Option<String>,
    /// A new deadline.
    pub deadline: Option<String>,
    /// A new time of day.
    pub time: Option<String>,
    /// Move it to this day. A completed todo cannot move to a later day.
    pub date: Option<String>,
    /// Tick it off or reopen it.
    pub completed: Option<bool>,
    /// Add focus time, 1 to 600 minutes.
    pub add_focus_minutes: Option<u32>,
}

impl Update {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(Update {
    with_title => title: Option<String>,
    with_project => project: Option<String>,
    with_note => note: Option<String>,
    with_deadline => deadline: Option<String>,
    with_time => time: Option<String>,
    with_date => date: Option<String>,
    with_completed => completed: Option<bool>,
    with_add_focus_minutes => add_focus_minutes: Option<u32>,
});

/// Some todos changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Changed {
    /// Today's date.
    pub date: String,
}

impl Changed {
    pub const fn new(date: String) -> Self {
        Self { date }
    }
}

service! {
    /// The user's todos.
    pub trait Todos as TodosV1 = "todos/v1" {
        /// The todos of a day.
        async fn list(List) -> Listing;
        /// One todo of today or a later day. `not-found` if there is none.
        async fn get(Id) -> Todo;
        /// The days in a range that hold anything, oldest first.
        async fn days(Range) -> Vec<Day>, items;
        /// Add a todo.
        async fn add(Add) -> Todo;
        /// Change a todo of today or a later day.
        async fn update(Update) -> Todo;
        /// Remove a todo of today or a later day.
        async fn remove(Id) -> ();
        /// Todos changed; list again.
        event changed -> Changed;
    }
}
