//! `countdowns/v1`: the user's countdown dates and anniversaries with precomputed day deltas,
//! meant for the countdown plugin to provide. No plugin provides it yet, so outside tests every call
//! fails with `not-ready`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "countdowns/v1";

/// Whether an entry's date was configured on the solar or lunar calendar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum CalendarKind {
    /// Gregorian solar calendar.
    #[default]
    Solar,
    /// Chinese lunar calendar.
    Lunar,
    /// A calendar from a newer version.
    #[serde(other)]
    Unknown,
}

/// Whether an entry counts down to a target date or marks an anniversary.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Kind {
    /// Counts days until (or since) a target date.
    #[default]
    Countdown,
    /// Marks a recurring or elapsed anniversary.
    Anniversary,
    /// A kind from a newer version.
    #[serde(other)]
    Unknown,
}

/// Chinese lunar date fields of a [`CalendarKind::Lunar`] entry.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct LunarDate {
    /// Lunar year when stored (`1900..=2100`); `None` when omitted.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub year: Option<i32>,
    /// Lunar month (`1..=12`).
    pub month: u8,
    /// Lunar day (`1..=30`).
    pub day: u8,
    /// `true` when [`LunarDate::month`] is a leap month.
    pub leap: bool,
}

impl LunarDate {
    /// A lunar month and day.
    pub const fn new(month: u8, day: u8) -> Self {
        Self {
            year: None,
            month,
            day,
            leap: false,
        }
    }
}

fuyu_api::setters!(LunarDate {
    with_year => year: Option<i32>,
    with_month => month: u8,
    with_day => day: u8,
    with_leap => leap: bool,
});

/// Monthly or weekly repeat schedule for a solar date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "every", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum RepeatRule {
    /// Repeats every month on the day of [`Entry::date`], clamped to the end of shorter months.
    Month,
    /// Repeats on selected days of the week (`0` for Sunday through `6` for Saturday).
    #[non_exhaustive]
    Week {
        /// Days of the week (`0..=6`, `0` = Sunday).
        #[serde(default)]
        weekdays: Vec<u8>,
    },
    /// A schedule from a newer version.
    #[serde(other)]
    Unknown,
}

impl RepeatRule {
    /// Monthly repeat rule.
    pub const fn month() -> Self {
        Self::Month
    }

    /// Weekly repeat rule on `weekdays` (`0` = Sunday through `6` = Saturday).
    pub const fn week(weekdays: Vec<u8>) -> Self {
        Self::Week { weekdays }
    }
}

/// One countdown or anniversary with its effective date and day delta.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Entry {
    /// Stays the same for the life of the entry.
    pub id: String,
    /// Display title.
    pub title: String,
    /// Configured solar date as `YYYY-MM-DD`.
    pub date: String,
    /// Effective solar date (`YYYY-MM-DD`) after applying any repeat schedule.
    pub effective_date: String,
    /// Calendar days from today to [`Entry::effective_date`] (negative when past, `0` today).
    pub days_left: i32,
    /// `true` when [`Entry::days_left`] is negative.
    pub past: bool,
    /// `true` when [`Entry::days_left`] is `0`.
    pub today: bool,
    /// Whether the date was entered on the solar or lunar calendar.
    pub calendar: CalendarKind,
    /// Lunar date fields when [`Entry::calendar`] is [`CalendarKind::Lunar`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lunar: Option<LunarDate>,
    /// Starred by the user as the primary entry.
    pub pinned: bool,
    /// Countdown or anniversary.
    pub kind: Kind,
    /// `true` when the date repeats every year.
    pub repeat: bool,
    /// Set when a solar date repeats monthly or weekly.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub repeat_rule: Option<RepeatRule>,
}

impl Entry {
    /// A solar countdown entry for `date` (`YYYY-MM-DD`) with `days_left` days remaining.
    pub fn new(id: String, title: String, date: String, days_left: i32) -> Self {
        let effective_date = date.clone();
        Self {
            id,
            title,
            date,
            effective_date,
            days_left,
            past: days_left < 0,
            today: days_left == 0,
            ..Self::default()
        }
    }
}

fuyu_api::setters!(Entry {
    with_id => id: String,
    with_title => title: String,
    with_date => date: String,
    with_effective_date => effective_date: String,
    with_days_left => days_left: i32,
    with_past => past: bool,
    with_today => today: bool,
    with_calendar => calendar: CalendarKind,
    with_lunar => lunar: Option<LunarDate>,
    with_pinned => pinned: bool,
    with_kind => kind: Kind,
    with_repeat => repeat: bool,
    with_repeat_rule => repeat_rule: Option<RepeatRule>,
});

/// All configured countdowns and anniversaries.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listing {
    /// Entries in the user's configured order.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub items: Vec<Entry>,
    /// Id of the primary (pinned or nearest upcoming) entry, if any.
    pub primary_id: Option<String>,
    /// `true` while showing initial sample dates before the user edits the list.
    pub sample: bool,
    /// When this snapshot was computed, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Listing {
    /// An empty countdown listing.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listing {
    with_items => items: Vec<Entry>,
    with_primary_id => primary_id: Option<String>,
    with_sample => sample: bool,
    with_at_ms => at_ms: i64,
});

/// The primary (pinned or nearest upcoming) countdown entry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Primary {
    /// The primary entry; `None` when no entries are configured.
    pub item: Option<Entry>,
    /// Total number of configured entries.
    pub total: u32,
    /// `true` while showing initial sample dates.
    pub sample: bool,
    /// When this snapshot was computed, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Primary {
    /// An empty primary countdown answer.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Primary {
    with_item => item: Option<Entry>,
    with_total => total: u32,
    with_sample => sample: bool,
    with_at_ms => at_ms: i64,
});

service! {
    /// Read-only access to the user's countdowns and anniversaries.
    pub trait Countdowns as CountdownsV1 = "countdowns/v1" {
        /// All configured countdowns and anniversaries with precomputed day deltas.
        async fn list(()) -> Listing;
        /// The primary (pinned or nearest upcoming) entry.
        async fn primary(()) -> Primary;
        /// Fired when the countdown list, pinned entry, day boundary or settings change.
        event changed -> Listing;
    }
}

fn pick_primary(items: &[Entry], primary_id: Option<&str>) -> Option<Entry> {
    if let Some(id) = primary_id
        && let Some(found) = items.iter().find(|entry| entry.id == id)
    {
        return Some(found.clone());
    }
    if let Some(pinned) = items.iter().find(|entry| entry.pinned) {
        return Some(pinned.clone());
    }
    if let Some(upcoming) = items
        .iter()
        .filter(|entry| entry.days_left >= 0)
        .min_by_key(|entry| entry.days_left)
    {
        return Some(upcoming.clone());
    }
    items
        .iter()
        .min_by_key(|entry| std::cmp::Reverse(entry.days_left))
        .cloned()
}

/// In-memory [`Countdowns`] implementation for plugin tests.
#[derive(Default)]
pub struct FakeCountdowns(Mutex<Listing>);

impl FakeCountdowns {
    /// Set the full [`Listing`] answered by [`Countdowns::list`], filling `primary_id` if omitted.
    pub fn set(&self, mut listing: Listing) {
        if listing.primary_id.is_none() {
            listing.primary_id = pick_primary(&listing.items, None).map(|entry| entry.id);
        }
        *self.lock() = listing;
    }

    /// Set the entries directly and compute `primary_id` from pinned or nearest upcoming.
    pub fn set_items(&self, items: Vec<Entry>) {
        let primary_id = pick_primary(&items, None).map(|entry| entry.id);
        let mut held = self.lock();
        held.items = items;
        held.primary_id = primary_id;
    }

    fn lock(&self) -> MutexGuard<'_, Listing> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Countdowns for FakeCountdowns {
    fn list(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Listing, Failure>> {
        let listing = self.lock().clone();
        Box::pin(std::future::ready(Ok(listing)))
    }

    fn primary(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Primary, Failure>> {
        let held = self.lock();
        let primary = Primary {
            item: pick_primary(&held.items, held.primary_id.as_deref()),
            total: u32::try_from(held.items.len()).unwrap_or(u32::MAX),
            sample: held.sample,
            at_ms: held.at_ms,
        };
        Box::pin(std::future::ready(Ok(primary)))
    }
}
