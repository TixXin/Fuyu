//! `calendar/v1`: the meetings and all-day events of the user's calendars, provided by the
//! calendar plugin. Every calendar is merged here, including those other plugins add through
//! `calendar.source/v1`.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "calendar/v1";

/// One event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Event {
    /// Stays the same between reads; repeats of one event share it.
    pub uid: String,
    /// What it is called; may be empty.
    pub title: String,
    /// Start, milliseconds since the Unix epoch. An all-day event starts at local midnight.
    pub start_ms: i64,
    /// End, not included.
    pub end_ms: i64,
    /// A date without a time of day.
    pub all_day: bool,
    /// Where it takes place.
    pub location: Option<String>,
    /// An address to join the meeting with.
    pub meeting_link: Option<String>,
    /// The name of the calendar it comes from.
    pub calendar: String,
    /// The user declined the invitation.
    pub declined: bool,
    /// The user is shown as free during it.
    pub free: bool,
}

impl Event {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Event {
    with_uid => uid: String,
    with_title => title: String,
    with_start_ms => start_ms: i64,
    with_end_ms => end_ms: i64,
    with_all_day => all_day: bool,
    with_location => location: Option<String>,
    with_meeting_link => meeting_link: Option<String>,
    with_calendar => calendar: String,
    with_declined => declined: bool,
    with_free => free: bool,
});

/// A calendar that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Problem {
    /// The calendar.
    pub source_id: String,
    /// A stable code such as `calendar.syncing` or `calendar.linkExpired`.
    pub reason: String,
    /// The same in words for the user, without any address or password.
    pub message: String,
}

impl Problem {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Problem {
    with_source_id => source_id: String,
    with_reason => reason: String,
    with_message => message: String,
});

/// What to read.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Read {
    /// Read the calendars again before answering.
    pub refresh: bool,
}

impl Read {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Read { with_refresh => refresh: bool });

/// Everything the calendars hold around now: from the start of the month before this one to the end
/// of the month after it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Events {
    /// Ordered by start.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub events: Vec<Event>,
    /// Calendars that could not be read; their last events are still listed.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub problems: Vec<Problem>,
    /// When the calendars were last read; none before the first time.
    pub fetched_at_ms: Option<i64>,
    /// The first moment covered.
    pub from_ms: i64,
    /// The end of what is covered.
    pub to_ms: i64,
    /// How many calendars the user has.
    pub source_count: u32,
}

impl Events {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Events {
    with_events => events: Vec<Event>,
    with_problems => problems: Vec<Problem>,
    with_fetched_at_ms => fetched_at_ms: Option<i64>,
    with_from_ms => from_ms: i64,
    with_to_ms => to_ms: i64,
    with_source_count => source_count: u32,
});

/// One calendar the user added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Source {
    /// Its id.
    pub id: String,
    /// `ics`, `caldav`, `microsoftGraph` or `plugin`.
    pub kind: String,
    /// The name the user gave it.
    pub name: String,
    /// The server it is read from, or the plugin that adds it.
    pub host: String,
}

impl Source {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Source {
    with_id => id: String,
    with_kind => kind: String,
    with_name => name: String,
    with_host => host: String,
});

/// The calendars.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Sources {
    /// In the order they were added.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub sources: Vec<Source>,
}

impl Sources {
    pub const fn new(sources: Vec<Source>) -> Self {
        Self { sources }
    }
}

/// The events changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Changed {
    /// When the calendars were read.
    pub fetched_at_ms: i64,
}

impl Changed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Changed { with_fetched_at_ms => fetched_at_ms: i64 });

service! {
    /// The user's calendars.
    pub trait Calendar as CalendarV1 = "calendar/v1" {
        /// The events.
        async fn events(Read) -> Events;
        /// The calendars.
        async fn sources(()) -> Sources;
        /// The events changed; read again.
        event changed -> Changed;
    }
}

/// For tests of plugins that read calendars.
#[derive(Default)]
pub struct FakeCalendar(Mutex<Events>);

impl FakeCalendar {
    /// What [`Calendar::events`] answers from now on.
    pub fn set(&self, events: Events) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = events;
    }
}

impl Calendar for FakeCalendar {
    fn events(&self, _: Caller, _: Read) -> BoxFuture<'_, Result<Events, Failure>> {
        let events = self.0.lock().unwrap_or_else(PoisonError::into_inner).clone();
        Box::pin(async move { Ok(events) })
    }

    fn sources(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<Sources, Failure>> {
        Box::pin(async { Ok(Sources::default()) })
    }
}
