use std::collections::BTreeSet;

use crate::model::{Market, Quote, StockItem, market_of};

const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
const MINUTE_MS: i64 = 60_000;
const HOLIDAY_GRACE_MINUTES: u32 = 30;
const STEP_MS: i64 = 5 * 60_000;
const LOOKAHEAD_MS: i64 = 4 * DAY_MS;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Zone {
    Shanghai,
    HongKong,
    NewYork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ZonedParts {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub weekday: u8,
    pub minutes: u32,
    pub seconds: u32,
}

fn from_civil(year: i32, month: u32, day: u32) -> i64 {
    let year = i64::from(if month <= 2 { year - 1 } else { year });
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = i64::from((month + 9) % 12);
    let of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn to_civil(days: i64) -> (i32, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let part = (5 * of_year + 2) / 153;
    let day = of_year - (153 * part + 2) / 5 + 1;
    let month = if part < 10 { part + 3 } else { part - 9 };
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (
        i32::try_from(year).unwrap_or(1970),
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

fn first_sunday_day(year: i32, month: u32) -> u32 {
    let first_days = from_civil(year, month, 1);
    let weekday = (first_days + 4).rem_euclid(7);
    u32::try_from(1 + (7 - weekday) % 7).unwrap_or(1)
}

fn new_york_offset_minutes(at_ms: i64) -> i32 {
    let utc_days = at_ms.div_euclid(DAY_MS);
    let (year, _, _) = to_civil(utc_days);
    let march_second_sunday = first_sunday_day(year, 3) + 7;
    let nov_first_sunday = first_sunday_day(year, 11);
    let dst_start_utc = from_civil(year, 3, march_second_sunday) * DAY_MS + 7 * HOUR_MS;
    let dst_end_utc = from_civil(year, 11, nov_first_sunday) * DAY_MS + 6 * HOUR_MS;
    if at_ms >= dst_start_utc && at_ms < dst_end_utc {
        -240
    } else {
        -300
    }
}

pub fn zone_offset_minutes(zone: Zone, at_ms: i64) -> i32 {
    match zone {
        Zone::Shanghai | Zone::HongKong => 480,
        Zone::NewYork => new_york_offset_minutes(at_ms),
    }
}

pub fn parts_at_offset(at_ms: i64, offset_minutes: i32) -> ZonedParts {
    let local_ms = at_ms + i64::from(offset_minutes) * MINUTE_MS;
    let days = local_ms.div_euclid(DAY_MS);
    let day_ms = local_ms.rem_euclid(DAY_MS);
    let (year, month, day) = to_civil(days);
    let weekday = u8::try_from((days + 4).rem_euclid(7)).unwrap_or(0);
    let total_seconds = day_ms / 1_000;
    let minutes = u32::try_from(total_seconds / 60).unwrap_or(0);
    let seconds = u32::try_from(total_seconds % 60).unwrap_or(0);
    ZonedParts {
        year,
        month,
        day,
        weekday,
        minutes,
        seconds,
    }
}

pub fn zoned_parts(at_ms: i64, zone: Zone) -> ZonedParts {
    parts_at_offset(at_ms, zone_offset_minutes(zone, at_ms))
}

pub fn zoned_to_utc(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    zone: Zone,
) -> i64 {
    let guess = from_civil(year, month, day) * DAY_MS
        + i64::from(hour) * HOUR_MS
        + i64::from(minute) * MINUTE_MS
        + i64::from(second) * 1_000;
    let first_offset = zone_offset_minutes(zone, guess);
    let candidate = guess - i64::from(first_offset) * MINUTE_MS;
    let refined_offset = zone_offset_minutes(zone, candidate);
    guess - i64::from(refined_offset) * MINUTE_MS
}

pub fn exchange_zone(market: Market) -> Zone {
    match market {
        Market::Cn | Market::Other => Zone::Shanghai,
        Market::Hk => Zone::HongKong,
        Market::Us => Zone::NewYork,
    }
}

fn sessions(market: Market) -> &'static [(u32, u32)] {
    match market {
        Market::Cn => &[(9 * 60 + 15, 11 * 60 + 30), (13 * 60, 15 * 60)],
        Market::Hk => &[(9 * 60 + 30, 12 * 60), (13 * 60, 16 * 60 + 10)],
        Market::Us => &[(9 * 60 + 30, 16 * 60)],
        Market::Other => &[],
    }
}

fn same_day(a: ZonedParts, b: ZonedParts) -> bool {
    a.year == b.year && a.month == b.month && a.day == b.day
}

pub fn is_session_time(market: Market, at_ms: i64) -> bool {
    if market == Market::Other {
        return false;
    }
    let now = zoned_parts(at_ms, exchange_zone(market));
    if now.weekday == 0 || now.weekday == 6 {
        return false;
    }
    sessions(market)
        .iter()
        .any(|(start, end)| now.minutes >= *start && now.minutes < *end)
}

pub fn looks_like_holiday<'a>(
    market: Market,
    at_ms: i64,
    quotes: impl IntoIterator<Item = Option<&'a Quote>>,
) -> bool {
    if market == Market::Other || !is_session_time(market, at_ms) {
        return false;
    }
    let zone = exchange_zone(market);
    let now = zoned_parts(at_ms, zone);
    let Some((first_open, _)) = sessions(market).first().copied() else {
        return false;
    };
    if now.minutes < first_open + HOLIDAY_GRACE_MINUTES {
        return false;
    }
    let times: Vec<i64> = quotes
        .into_iter()
        .flatten()
        .filter_map(|quote| quote.time)
        .collect();
    if times.is_empty() {
        return false;
    }
    times
        .into_iter()
        .all(|time| !same_day(zoned_parts(time, zone), now))
}

pub fn watched_markets(stocks: &[StockItem]) -> BTreeSet<Market> {
    stocks.iter().map(|stock| market_of(&stock.id)).collect()
}

pub fn any_open(markets: &BTreeSet<Market>, at_ms: i64) -> bool {
    for market in markets {
        if *market == Market::Other {
            if [Market::Cn, Market::Hk, Market::Us]
                .into_iter()
                .any(|known| is_session_time(known, at_ms))
            {
                return true;
            }
        } else if is_session_time(*market, at_ms) {
            return true;
        }
    }
    false
}

pub fn next_open_at(markets: &BTreeSet<Market>, at_ms: i64) -> Option<i64> {
    if markets.is_empty() {
        return None;
    }
    let rem = at_ms.rem_euclid(STEP_MS);
    let start = if rem == 0 { at_ms } else { at_ms + (STEP_MS - rem) };
    let mut probe = start;
    let limit = at_ms + LOOKAHEAD_MS;
    while probe <= limit {
        if any_open(markets, probe) {
            return Some(probe);
        }
        probe += STEP_MS;
    }
    None
}

pub fn local_clock(at_ms: i64, offset_minutes: i32) -> String {
    let parts = parts_at_offset(at_ms, offset_minutes);
    format!("{:02}:{:02}", parts.minutes / 60, parts.minutes % 60)
}

pub fn quote_clock(at_ms: i64, now_ms: i64, offset_minutes: i32) -> String {
    let date = parts_at_offset(at_ms, offset_minutes);
    let today = parts_at_offset(now_ms, offset_minutes);
    let hhmm = format!("{:02}:{:02}", date.minutes / 60, date.minutes % 60);
    if same_day(date, today) {
        hhmm
    } else {
        format!("{}/{} {hhmm}", date.month, date.day)
    }
}
