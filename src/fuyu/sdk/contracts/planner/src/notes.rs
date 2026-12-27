//! `notes/v1`: the note of each day, kept by the daily notes plugin.
//!
//! A day is the user's logical day as `YYYY-MM-DD`: it starts at the hour set in the notes
//! plugin. When a day is over its note is frozen; [`Notes::get`] answers that copy from then on,
//! even if the note is edited later.
//!
//! Pictures are lines of the form `![label](<path>)`. The paths handed out are full ones.

use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "notes/v1";

/// Which day to read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ask {
    /// `YYYY-MM-DD`; `None` for today. A day after today is `bad-params`.
    pub date: Option<String>,
}

impl Ask {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Ask { with_date => date: Option<String> });

/// The note of one day.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Daily {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The text. For today without anything written it is the user's template; for a past day
    /// without anything written it is empty.
    pub note: String,
    /// The day is over.
    pub archived: bool,
}

impl Daily {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Daily { with_date => date: String, with_note => note: String, with_archived => archived: bool });

/// Change today's note: exactly one of the two.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Write {
    /// Replace the whole note.
    pub note: Option<String>,
    /// Add this on a line of its own at the end.
    pub append: Option<String>,
}

impl Write {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Write { with_note => note: Option<String>, with_append => append: Option<String> });

/// Copy a picture into today's note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Attach {
    /// A full path to a PNG, JPEG, WebP, GIF or BMP file of at most 25 MB.
    pub path: String,
    /// What to call it, such as "Screenshot".
    #[serde(default)]
    pub label: String,
}

impl Attach {
    pub fn new(path: String) -> Self {
        Self { path, ..Self::default() }
    }
}

fuyu_api::setters!(Attach { with_label => label: String });

/// A range of days, both ends included.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Range {
    /// `YYYY-MM-DD`.
    pub from: String,
    /// `YYYY-MM-DD`, not before `from`.
    pub to: String,
}

impl Range {
    pub const fn new(from: String, to: String) -> Self {
        Self { from, to }
    }
}

/// A day that has a note.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Day {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The day is over.
    pub archived: bool,
}

impl Day {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Day { with_date => date: String, with_archived => archived: bool });

/// The days of a range that have something written, beyond the template, oldest first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Days {
    /// The days.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub days: Vec<Day>,
}

impl Days {
    pub const fn new(days: Vec<Day>) -> Self {
        Self { days }
    }
}

/// Notes of these days are different now. Told once the writing has stopped for a moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Changed {
    /// `YYYY-MM-DD`, oldest first.
    pub dates: Vec<String>,
}

impl Changed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Changed { with_dates => dates: Vec<String> });

service! {
    /// The note of each day.
    pub trait Notes as NotesV1 = "notes/v1" {
        /// The note of one day.
        async fn get(Ask) -> Daily;
        /// Replace today's note or add a line to it.
        async fn set(Write) -> Daily;
        /// Copy a picture into today's note.
        async fn attach(Attach) -> Daily;
        /// Which days of a range have something written.
        async fn days(Range) -> Days;
        /// Notes are different now.
        event changed -> Changed;
    }
}

#[derive(Default)]
struct Held {
    today: String,
    notes: BTreeMap<String, String>,
}

/// For tests of plugins that use the notes: it keeps what it is given in memory.
#[derive(Default)]
pub struct FakeNotes(Mutex<Held>);

impl FakeNotes {
    /// Which day is today.
    pub fn set_today(&self, date: &str) {
        self.lock().today = date.to_owned();
    }

    /// Put a note on a day.
    pub fn put(&self, date: &str, note: &str) {
        self.lock().notes.insert(date.to_owned(), note.to_owned());
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn daily(&self, date: Option<String>) -> Result<Daily, Failure> {
        let held = self.lock();
        let date = date.unwrap_or_else(|| held.today.clone());
        if date > held.today {
            return Err(Failure::new(Failure::BAD_PARAMS, "there is no note for a day to come"));
        }
        let note = held.notes.get(&date).cloned().unwrap_or_default();
        Ok(Daily { archived: date < held.today, date, note })
    }

    fn append(&self, line: &str) -> Result<Daily, Failure> {
        {
            let mut held = self.lock();
            let today = held.today.clone();
            let note = held.notes.entry(today).or_default();
            if !note.is_empty() && !note.ends_with('\n') {
                note.push('\n');
            }
            note.push_str(line);
        }
        self.daily(None)
    }
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

fn done<T: Send + 'static>(value: Result<T, Failure>) -> Answer<'static, T> {
    Box::pin(std::future::ready(value))
}

impl Notes for FakeNotes {
    fn get(&self, _caller: Caller, request: Ask) -> Answer<'_, Daily> {
        done(self.daily(request.date))
    }

    fn set(&self, _caller: Caller, request: Write) -> Answer<'_, Daily> {
        done(match (request.note, request.append) {
            (Some(note), None) => {
                let today = self.lock().today.clone();
                self.put(&today, &note);
                self.daily(None)
            }
            (None, Some(line)) => self.append(&line),
            _ => Err(Failure::new(Failure::BAD_PARAMS, "send either note or append")),
        })
    }

    fn attach(&self, _caller: Caller, request: Attach) -> Answer<'_, Daily> {
        done(self.append(&format!("![{}](<{}>)", request.label, request.path)))
    }

    fn days(&self, _caller: Caller, request: Range) -> Answer<'_, Days> {
        let held = self.lock();
        let days = held
            .notes
            .iter()
            .filter(|(date, note)| **date >= request.from && **date <= request.to && !note.trim().is_empty())
            .map(|(date, _)| Day { date: date.clone(), archived: *date < held.today })
            .collect();
        done(Ok(Days { days }))
    }
}
