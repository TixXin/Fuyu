use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};

use crate::words::Lang;

const YEARS: std::ops::RangeInclusive<i16> = 1..=9999;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Day(Date);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Month {
    year: i16,
    month: i8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
}

impl Day {
    pub fn new(year: i16, month: i8, day: i8) -> Option<Self> {
        Date::new(year, month, day).ok().filter(|date| YEARS.contains(&date.year())).map(Self)
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().splitn(3, '-');
        let (year, month, day) = (parts.next()?, parts.next()?, parts.next()?);
        Self::new(year.parse().ok()?, month.parse().ok()?, day.parse().ok()?)
    }

    pub fn year(self) -> i16 {
        self.0.year()
    }

    pub fn month(self) -> i8 {
        self.0.month()
    }

    pub fn day(self) -> i8 {
        self.0.day()
    }

    pub fn plus(self, days: i64) -> Option<Self> {
        self.0.checked_add(days.days()).ok().filter(|date| YEARS.contains(&date.year())).map(Self)
    }

    pub fn week(self) -> i8 {
        self.0.iso_week_date().week()
    }

    pub(crate) fn since_start(self, start: WeekStart) -> i64 {
        let day = self.0.weekday();
        i64::from(match start {
            WeekStart::Monday => day.to_monday_zero_offset(),
            WeekStart::Sunday => day.to_sunday_zero_offset(),
        })
    }

    pub(crate) fn weekend(self) -> bool {
        self.0.weekday().to_monday_zero_offset() >= 5
    }

    pub(crate) fn now(now: u64, zone: &TimeZone) -> (Self, u64) {
        let known = || {
            let at = Timestamp::from_millisecond(i64::try_from(now).ok()?).ok()?.to_zoned_datetime(zone.clone());
            let next = at.date().tomorrow().ok()?.to_zoned_datetime(zone.clone()).ok()?.timestamp().as_millisecond();
            Some((Self(at.date()), u64::try_from(next).ok()?.saturating_sub(now).max(1)))
        };
        known().unwrap_or((Self(Date::constant(1970, 1, 1)), 86_400_000))
    }

    pub(crate) fn weekday(self, lang: Lang) -> String {
        match lang {
            Lang::Zh => ["一", "二", "三", "四", "五", "六", "日"][self.since_start(WeekStart::Monday) as usize].to_owned(),
            Lang::En => self.0.strftime("%a").to_string(),
        }
    }

    pub(crate) fn said(self, lang: Lang) -> String {
        match lang {
            Lang::Zh => format!("{}月{}日 星期{}", self.month(), self.day(), self.weekday(lang)),
            Lang::En => self.0.strftime("%A, %B %-d").to_string(),
        }
    }
}

impl std::fmt::Display for Day {
    fn fmt(&self, form: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(form, "{:04}-{:02}-{:02}", self.year(), self.month(), self.day())
    }
}

impl Month {
    pub fn new(year: i16, month: i8) -> Option<Self> {
        Day::new(year, month, 1).map(Self::of)
    }

    pub fn of(day: Day) -> Self {
        Self { year: day.year(), month: day.month() }
    }

    pub const fn year(self) -> i16 {
        self.year
    }

    pub const fn month(self) -> i8 {
        self.month
    }

    pub fn first(self) -> Day {
        Day(Date::constant(self.year, self.month, 1))
    }

    pub fn has(self, day: Day) -> bool {
        Self::of(day) == self
    }

    pub fn plus(self, months: i32) -> Option<Self> {
        let whole = i32::from(self.year) * 12 + i32::from(self.month) - 1 + months;
        Self::new(i16::try_from(whole.div_euclid(12)).ok()?, i8::try_from(whole.rem_euclid(12) + 1).ok()?)
    }

    pub fn on(self, day: i8) -> Day {
        (28..=day).rev().find_map(|day| Day::new(self.year, self.month, day)).or_else(|| Day::new(self.year, self.month, day)).unwrap_or_else(|| self.first())
    }

    pub fn days(self, start: WeekStart) -> [Option<Day>; 42] {
        let first = self.first();
        let before = first.since_start(start);
        std::array::from_fn(|at| first.plus(at as i64 - before))
    }

    pub(crate) fn title(self, lang: Lang) -> String {
        match lang {
            Lang::Zh => format!("{}年{}月", self.year, self.month),
            Lang::En => self.first().0.strftime("%B %Y").to_string(),
        }
    }
}
