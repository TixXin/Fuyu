pub const DAY_MS: i64 = 86_400_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const MINUTE_MS: i64 = 60_000;

pub fn from_civil(year: i32, month: u32, day: u32) -> i32 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = i32::try_from((month + 9) % 12).unwrap_or(0);
    let of_year = (153 * shifted + 2) / 5 + i32::try_from(day).unwrap_or(1) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

pub fn to_civil(number: i32) -> (i32, u32, u32) {
    let shifted = number + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let part = (5 * of_year + 2) / 153;
    let day = of_year - (153 * part + 2) / 5 + 1;
    let month = if part < 10 { part + 3 } else { part - 9 };
    let year = year_of_era + era * 400 + i32::from(month <= 2);
    (year, u32::try_from(month).unwrap_or(1), u32::try_from(day).unwrap_or(1))
}

pub fn month_len(year: i32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

pub fn format(number: i32) -> String {
    let (year, month, day) = to_civil(number);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn parts(date: &str) -> Option<(i32, u32, u32)> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes
            .iter()
            .enumerate()
            .all(|(at, byte)| if at == 4 || at == 7 { *byte == b'-' } else { byte.is_ascii_digit() });
    if !shaped {
        return None;
    }
    let year = date[..4].parse().ok()?;
    let month = date[5..7].parse().ok()?;
    let day = date[8..].parse().ok()?;
    ((1..=12).contains(&month) && day >= 1 && day <= month_len(year, month)).then_some((year, month, day))
}

pub fn number(date: &str) -> Option<i32> {
    parts(date).map(|(year, month, day)| from_civil(year, month, day))
}

pub fn valid(date: &str) -> bool {
    parts(date).is_some()
}

pub fn of(year: i32, month: u32, day: u32) -> String {
    format(from_civil(year, month, day.min(month_len(year, month))))
}

pub fn add(date: &str, days: i32) -> String {
    number(date).map_or_else(|| date.to_owned(), |n| format(n.saturating_add(days)))
}

pub fn between(from: &str, to: &str) -> i32 {
    match (number(from), number(to)) {
        (Some(a), Some(b)) => b - a,
        _ => 0,
    }
}

pub fn weekday_sun0(date: &str) -> u8 {
    number(date).map_or(0, |n| u8::try_from((n + 4).rem_euclid(7)).unwrap_or(0))
}

pub fn sun0_to_mon1(day: u8) -> u8 {
    if day == 0 { 7 } else { day }
}

pub fn mon1_to_sun0(day: u8) -> u8 {
    if day == 7 { 0 } else { day }
}

pub fn occurrence_in(date: &str, year: i32) -> String {
    let Some((_, month, day)) = parts(date) else {
        return date.to_owned();
    };
    of(year, month, day)
}

pub fn month_day_in(date: &str, year: i32, month: u32) -> String {
    let Some((_, _, day)) = parts(date) else {
        return date.to_owned();
    };
    of(year, month, day)
}

pub fn next_weekday(from: &str, weekdays: &[u8]) -> String {
    for step in 0..7 {
        let candidate = add(from, step);
        if weekdays.contains(&weekday_sun0(&candidate)) {
            return candidate;
        }
    }
    from.to_owned()
}

pub fn clock(text: &str) -> Option<(u32, u32)> {
    let (hour, minute) = text.trim().split_once(':')?;
    let digits = |part: &str, least: usize| (least..=2).contains(&part.len()) && part.bytes().all(|b| b.is_ascii_digit());
    if !digits(hour, 1) || !digits(minute, 2) {
        return None;
    }
    let (hour, minute) = (hour.parse().ok()?, minute.parse().ok()?);
    (hour < 24 && minute < 60).then_some((hour, minute))
}

pub fn today_from(now_ms: i64, offset_min: i32) -> String {
    let local = now_ms + i64::from(offset_min) * MINUTE_MS;
    format(i32::try_from(local.div_euclid(DAY_MS)).unwrap_or(0))
}

pub fn wall(date: &str, hour: u32, minute: u32, offset_min: i32) -> Option<i64> {
    let days = i64::from(number(date)?);
    let local = days * DAY_MS + i64::from(hour) * HOUR_MS + i64::from(minute) * MINUTE_MS;
    Some(local - i64::from(offset_min) * MINUTE_MS)
}
