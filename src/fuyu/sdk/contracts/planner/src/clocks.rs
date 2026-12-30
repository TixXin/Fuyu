//! `world-clocks/v1`: the user's configured world clock cities and display format, meant for
//! the world clock plugin to provide. No plugin provides it yet, so outside tests every call fails
//! with `not-ready`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "world-clocks/v1";
/// Maximum number of cities configured in the world clock.
pub const MAX_CITIES: usize = 24;

/// Preferred 12/24-hour clock format for world clocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum TimeFormat {
    /// Follow the operating system's 12/24-hour clock preference.
    #[default]
    System,
    /// 24-hour clock (`09:05`).
    #[serde(rename = "24", alias = "24h")]
    H24,
    /// 12-hour clock (`9:05 AM`).
    #[serde(rename = "12", alias = "12h")]
    H12,
    /// A format from a newer version.
    #[serde(other)]
    Unknown,
}

/// One configured world clock city.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct City {
    /// Stays the same for the life of the city entry.
    pub id: String,
    /// IANA time zone identifier, such as `Asia/Tokyo` or `America/New_York`.
    pub time_zone: String,
    /// Chinese city name.
    pub label_zh: String,
    /// English city name.
    pub label_en: String,
    /// Short code of up to four uppercase letters, such as `TYO` or `NYC`.
    pub short_code: String,
    /// Starred by the user as the focused city shown on the collapsed bar.
    pub pinned: bool,
    /// Custom display name set by the user; overrides [`City::label_zh`] and [`City::label_en`] when present.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

impl City {
    /// A city with `id` and IANA `time_zone`.
    pub fn new(id: String, time_zone: String) -> Self {
        Self {
            id,
            time_zone,
            ..Self::default()
        }
    }

    /// Display label for `locale`, preferring [`City::name`] when non-empty.
    pub fn display_name(&self, locale: &str) -> &str {
        if let Some(custom) = self.name.as_deref()
            && !custom.is_empty()
        {
            return custom;
        }
        let primary_zh = locale
            .as_bytes()
            .get(..2)
            .is_some_and(|head| head.eq_ignore_ascii_case(b"zh"));
        let (first, second) = if primary_zh {
            (self.label_zh.as_str(), self.label_en.as_str())
        } else {
            (self.label_en.as_str(), self.label_zh.as_str())
        };
        if !first.is_empty() {
            first
        } else if !second.is_empty() {
            second
        } else {
            self.time_zone.as_str()
        }
    }
}

fuyu_api::setters!(City {
    with_id => id: String,
    with_time_zone => time_zone: String,
    with_label_zh => label_zh: String,
    with_label_en => label_en: String,
    with_short_code => short_code: String,
    with_pinned => pinned: bool,
    with_name => name: Option<String>,
});

/// All configured world clock cities and display settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Cities {
    /// Configured cities in the user's order, at most [`MAX_CITIES`].
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub cities: Vec<City>,
    /// Id of the focused (starred, or first) city, if any.
    pub focused_id: Option<String>,
    /// Preferred 12/24-hour display format.
    pub time_format: TimeFormat,
    /// Whether seconds are shown.
    pub show_seconds: bool,
    /// When this snapshot was taken, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Cities {
    /// An empty world clock snapshot.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Cities {
    with_cities => cities: Vec<City>,
    with_focused_id => focused_id: Option<String>,
    with_time_format => time_format: TimeFormat,
    with_show_seconds => show_seconds: bool,
    with_at_ms => at_ms: i64,
});

/// The focused (starred, or first) world clock city and display settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Focused {
    /// The focused city; `None` when no cities are configured.
    pub city: Option<City>,
    /// Total number of configured cities.
    pub total: u32,
    /// Preferred 12/24-hour display format.
    pub time_format: TimeFormat,
    /// Whether seconds are shown.
    pub show_seconds: bool,
    /// When this snapshot was taken, milliseconds since the Unix epoch.
    #[serde(alias = "at")]
    pub at_ms: i64,
}

impl Focused {
    /// An empty focused world clock answer.
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Focused {
    with_city => city: Option<City>,
    with_total => total: u32,
    with_time_format => time_format: TimeFormat,
    with_show_seconds => show_seconds: bool,
    with_at_ms => at_ms: i64,
});

service! {
    /// Read-only access to the user's world clock cities and display format.
    pub trait WorldClocks as WorldClocksV1 = "world-clocks/v1" {
        /// Configured cities and display format.
        async fn cities(()) -> Cities;
        /// The focused (starred, or first) city and display format.
        async fn focused(()) -> Focused;
        /// Fired when the city list, focused city or display format changes.
        event changed -> Cities;
    }
}

fn pick_focused(cities: &[City], focused_id: Option<&str>) -> Option<City> {
    if let Some(id) = focused_id
        && let Some(found) = cities.iter().find(|city| city.id == id)
    {
        return Some(found.clone());
    }
    cities
        .iter()
        .find(|city| city.pinned)
        .or_else(|| cities.first())
        .cloned()
}

/// In-memory [`WorldClocks`] implementation for plugin tests.
#[derive(Default)]
pub struct FakeWorldClocks(Mutex<Cities>);

impl FakeWorldClocks {
    /// Set the full [`Cities`] snapshot, filling `focused_id` from the pinned or first city if omitted.
    pub fn set(&self, mut cities: Cities) {
        if cities.focused_id.is_none() {
            cities.focused_id = pick_focused(&cities.cities, None).map(|city| city.id);
        }
        *self.lock() = cities;
    }

    /// Set the city list directly and compute `focused_id` from the pinned or first city.
    pub fn set_cities(&self, list: Vec<City>) {
        let focused_id = pick_focused(&list, None).map(|city| city.id);
        let mut held = self.lock();
        held.cities = list;
        held.focused_id = focused_id;
    }

    fn lock(&self) -> MutexGuard<'_, Cities> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl WorldClocks for FakeWorldClocks {
    fn cities(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Cities, Failure>> {
        let cities = self.lock().clone();
        Box::pin(std::future::ready(Ok(cities)))
    }

    fn focused(&self, _caller: Caller, (): ()) -> BoxFuture<'_, Result<Focused, Failure>> {
        let held = self.lock();
        let focused = Focused {
            city: pick_focused(&held.cities, held.focused_id.as_deref()),
            total: u32::try_from(held.cities.len()).unwrap_or(u32::MAX),
            time_format: held.time_format,
            show_seconds: held.show_seconds,
            at_ms: held.at_ms,
        };
        Box::pin(std::future::ready(Ok(focused)))
    }
}
