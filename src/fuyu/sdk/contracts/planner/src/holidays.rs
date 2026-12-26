//! `holidays/v1`: public holidays and make-up workdays, provided by the calendar plugin without the
//! user adding any calendar. Without the calendar plugin, take Monday to Friday as workdays.

use std::sync::{Mutex, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "holidays/v1";

/// A range of days, both ends included, as `YYYY-MM-DD`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Between {
    /// First day.
    pub from: String,
    /// Last day.
    pub to: String,
}

impl Between {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Between { with_from => from: String, with_to => to: String });

/// A day that differs from the usual week.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Day {
    /// `YYYY-MM-DD`.
    pub date: String,
    /// The name of the holiday.
    pub name: String,
    /// A day off; otherwise a weekend day that is worked.
    pub off: bool,
}

impl Day {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Day { with_date => date: String, with_name => name: String, with_off => off: bool });

/// The special days of a range.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Days {
    /// Ordered by date. A day not listed follows the week.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub days: Vec<Day>,
    /// Years of the range for which nothing is known yet.
    #[serde(deserialize_with = "fuyu_api::read_items")]
    pub unknown_years: Vec<i32>,
}

impl Days {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Days { with_days => days: Vec<Day>, with_unknown_years => unknown_years: Vec<i32> });

/// What is known about holidays changed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Changed {
    /// The years that changed.
    pub years: Vec<i32>,
}

impl Changed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Changed { with_years => years: Vec<i32> });

service! {
    /// Holidays of mainland China, with what a subscribed holiday calendar says on top.
    pub trait Holidays as HolidaysV1 = "holidays/v1" {
        /// The special days of a range of at most three years.
        async fn days(Between) -> Days;
        /// Ask again.
        event changed -> Changed;
    }
}

/// For tests of plugins that ask about holidays.
#[derive(Default)]
pub struct FakeHolidays(Mutex<Vec<Day>>);

impl FakeHolidays {
    /// The days known from now on.
    pub fn set(&self, days: Vec<Day>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = days;
    }
}

impl Holidays for FakeHolidays {
    fn days(&self, _: Caller, between: Between) -> BoxFuture<'_, Result<Days, Failure>> {
        let days = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|day| day.date >= between.from && day.date <= between.to)
            .cloned()
            .collect();
        Box::pin(async move {
            Ok(Days {
                days,
                unknown_years: Vec::new(),
            })
        })
    }
}
