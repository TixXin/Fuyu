use std::collections::BTreeSet;

pub const MINUTE_MS: i64 = 60_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const DAY_MS: i64 = 86_400_000;
pub const KEEP_DAILY_DAYS: i64 = 70;

const BOUNDARY_HOURS: [i64; 6] = [6, 11, 14, 18, 23, 24];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Greeting {
    Night,
    Morning,
    Noon,
    Afternoon,
    Evening,
}

impl Greeting {
    pub fn of_hour(hour: u32) -> Self {
        if !(6..23).contains(&hour) {
            Self::Night
        } else if hour < 11 {
            Self::Morning
        } else if hour < 14 {
            Self::Noon
        } else if hour < 18 {
            Self::Afternoon
        } else {
            Self::Evening
        }
    }

    pub fn text_key(self) -> &'static str {
        match self {
            Self::Night => "today.night",
            Self::Morning => "today.morning",
            Self::Noon => "today.noon",
            Self::Afternoon => "today.afternoon",
            Self::Evening => "today.evening",
        }
    }

    pub fn icon(self) -> &'static str {
        match self {
            Self::Night | Self::Evening => "moon",
            Self::Morning => "sunrise",
            Self::Noon | Self::Afternoon => "sun",
        }
    }
}

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

pub fn days_from_civil(year: i32, month: u8, day: u8) -> i64 {
    let y = i64::from(year) - i64::from(month <= 2);
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = u64::from(month);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + u64::from(day) - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe as i64 - 719_468
}

pub fn civil_from_days(days: i64) -> (i32, u8, u8) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + i64::from(m <= 2)) as i32;
    (year, m as u8, d as u8)
}

pub fn day_key_from_days(days: i64) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn parse_day_key(text: &str) -> Option<i64> {
    let bytes = text.as_bytes();
    if bytes.len() != 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = text.get(0..4)?.parse().ok()?;
    let month: u8 = text.get(5..7)?.parse().ok()?;
    let day: u8 = text.get(8..10)?.parse().ok()?;
    if !(1..=9999).contains(&year) || !(1..=12).contains(&month) {
        return None;
    }
    let max_day = days_in_month(year, month);
    if day == 0 || day > max_day {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

pub fn iso_weekday(days: i64) -> u8 {
    ((days + 3).rem_euclid(7) + 1) as u8
}

pub fn weekday_key(weekday: u8, short: bool) -> &'static str {
    match (weekday, short) {
        (1, false) => "weekday.mon",
        (2, false) => "weekday.tue",
        (3, false) => "weekday.wed",
        (4, false) => "weekday.thu",
        (5, false) => "weekday.fri",
        (6, false) => "weekday.sat",
        (_, false) => "weekday.sun",
        (1, true) => "weekday.monShort",
        (2, true) => "weekday.tueShort",
        (3, true) => "weekday.wedShort",
        (4, true) => "weekday.thuShort",
        (5, true) => "weekday.friShort",
        (6, true) => "weekday.satShort",
        (_, true) => "weekday.sunShort",
    }
}

pub fn month_key(month: u8) -> &'static str {
    match month {
        1 => "month.m1",
        2 => "month.m2",
        3 => "month.m3",
        4 => "month.m4",
        5 => "month.m5",
        6 => "month.m6",
        7 => "month.m7",
        8 => "month.m8",
        9 => "month.m9",
        10 => "month.m10",
        11 => "month.m11",
        _ => "month.m12",
    }
}

pub fn week_days(today_days: i64) -> [i64; 7] {
    let monday = today_days - i64::from(iso_weekday(today_days) - 1);
    std::array::from_fn(|at| monday + at as i64)
}

pub fn last_days(today_days: i64, count: usize) -> Vec<String> {
    (0..count)
        .map(|at| day_key_from_days(today_days - (count - 1 - at) as i64))
        .collect()
}

pub fn streak_length(checkins: &BTreeSet<String>, today_days: i64) -> u32 {
    let today = day_key_from_days(today_days);
    let mut cursor = if checkins.contains(&today) {
        today_days
    } else {
        today_days - 1
    };
    let mut count = 0;
    while checkins.contains(&day_key_from_days(cursor)) {
        count += 1;
        cursor -= 1;
    }
    count
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YearStats {
    pub year: i32,
    pub ratio: f64,
    pub percent: u32,
    pub days_left: i64,
}

pub fn year_stats(local_ms: i64) -> YearStats {
    let today_days = local_ms.div_euclid(DAY_MS);
    let (year, _, _) = civil_from_days(today_days);
    let start_days = days_from_civil(year, 1, 1);
    let end_days = days_from_civil(year + 1, 1, 1);
    let start_ms = start_days * DAY_MS;
    let end_ms = end_days * DAY_MS;
    let span = (end_ms - start_ms).max(1) as f64;
    let ratio = ((local_ms - start_ms) as f64 / span).clamp(0.0, 1.0);
    let percent = (ratio * 100.0).floor() as u32;
    YearStats {
        year,
        ratio,
        percent: percent.min(100),
        days_left: (end_days - today_days).max(0),
    }
}

pub fn local_clock(local_ms: i64) -> (i64, u32, u32) {
    let days = local_ms.div_euclid(DAY_MS);
    let in_day = local_ms.rem_euclid(DAY_MS);
    let hour = (in_day / HOUR_MS) as u32;
    let minute = ((in_day / MINUTE_MS) % 60) as u32;
    (days, hour, minute)
}

pub fn next_boundary_utc_ms(now_utc_ms: u64, utc_offset_min: i32) -> i64 {
    let offset_ms = i64::from(utc_offset_min) * MINUTE_MS;
    let local_ms = (now_utc_ms as i64).saturating_add(offset_ms);
    let days = local_ms.div_euclid(DAY_MS);
    let in_day = local_ms.rem_euclid(DAY_MS);
    let next_in_day = BOUNDARY_HOURS
        .into_iter()
        .map(|hour| hour * HOUR_MS)
        .find(|at| *at > in_day)
        .unwrap_or(DAY_MS);
    days * DAY_MS + next_in_day - offset_ms
}
