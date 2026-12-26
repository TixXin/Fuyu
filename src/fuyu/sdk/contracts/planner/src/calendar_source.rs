//! `calendar.source/v1`: how other plugins add a calendar. The calendar plugin provides it and keeps
//! what it is given, so its page, reminders and `calendar/v1` all see the same events.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use crate::calendar::Event;

/// The service name.
pub const SERVICE: &str = "calendar.source/v1";
/// The most events one [`Feed`] keeps.
pub const MAX_EVENTS: usize = 1_000;
/// The most calendars all plugins together can add.
pub const MAX_FEEDS: usize = 8;

/// The time the calendar shows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Window {
    /// The first moment, milliseconds since the Unix epoch.
    pub from_ms: i64,
    /// The end, not included.
    pub to_ms: i64,
}

impl Window {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Window { with_from_ms => from_ms: i64, with_to_ms => to_ms: i64 });

/// Everything one calendar of the calling plugin holds. It replaces what was given before.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Feed {
    /// Lower case letters, digits, `.`, `_` and `-`, at most 63; one plugin's ids do not clash
    /// with another's.
    pub id: String,
    /// The name of the calendar, also used for events that name none.
    #[serde(default)]
    pub name: String,
    /// The events.
    pub events: Vec<Event>,
    /// Why the calendar could not be read; the events given before are kept when this is set and
    /// `events` is empty.
    pub problem: Option<String>,
}

impl Feed {
    pub fn new(id: String, events: Vec<Event>) -> Self {
        Self { id, events, ..Self::default() }
    }
}

fuyu_api::setters!(Feed { with_id => id: String, with_name => name: String, with_problem => problem: Option<String> });

/// One calendar of the calling plugin.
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

service! {
    /// Calendars added by plugins.
    pub trait CalendarSource as CalendarSourceV1 = "calendar.source/v1" {
        /// The time to give events for.
        async fn window(()) -> Window;
        /// Add or replace a calendar.
        async fn put(Feed) -> ();
        /// Take a calendar away; whether there was one.
        async fn remove(Id) -> bool;
        /// The calendar is reading again: give events for this time.
        event wanted -> Window;
    }
}
