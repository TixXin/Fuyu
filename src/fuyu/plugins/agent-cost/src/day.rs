pub const DAY_MS: i64 = 86_400_000;
pub const HOUR_MS: i64 = 3_600_000;
pub const MINUTE_MS: i64 = 60_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Periods {
    pub now_ms: i64,
    pub day_start: i64,
    pub week_start: i64,
}

pub fn month_len(year: i32, month: u32) -> u32 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        _ => 31,
    }
}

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
    (
        year,
        u32::try_from(month).unwrap_or(1),
        u32::try_from(day).unwrap_or(1),
    )
}

pub fn format_day(number: i32) -> String {
    let (year, month, day) = to_civil(number);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn parse_date_parts(date: &str) -> Option<(i32, u32, u32)> {
    let bytes = date.as_bytes();
    let shaped = bytes.len() == 10
        && bytes.iter().enumerate().all(|(at, byte)| {
            if at == 4 || at == 7 {
                *byte == b'-'
            } else {
                byte.is_ascii_digit()
            }
        });
    if !shaped {
        return None;
    }
    let year: i32 = date[..4].parse().ok()?;
    let month: u32 = date[5..7].parse().ok()?;
    let day: u32 = date[8..].parse().ok()?;
    ((1..=12).contains(&month) && day >= 1 && day <= month_len(year, month))
        .then_some((year, month, day))
}

pub fn day_number(date: &str) -> Option<i32> {
    parse_date_parts(date).map(|(year, month, day)| from_civil(year, month, day))
}

pub fn is_valid_date(date: &str) -> bool {
    parse_date_parts(date).is_some()
}

pub fn shift_date(date: &str, delta_days: i32) -> String {
    day_number(date).map_or_else(|| date.to_owned(), |num| format_day(num.saturating_add(delta_days)))
}

pub fn weekday_sun0(date: &str) -> u8 {
    day_number(date).map_or(0, |num| u8::try_from((num + 4).rem_euclid(7)).unwrap_or(0))
}

pub fn local_day_number(at_ms: i64, offset_min: i32) -> i32 {
    let local_ms = at_ms.saturating_add(i64::from(offset_min) * MINUTE_MS);
    i32::try_from(local_ms.div_euclid(DAY_MS)).unwrap_or(0)
}

pub fn local_date_key(at_ms: i64, offset_min: i32) -> String {
    format_day(local_day_number(at_ms, offset_min))
}

pub fn day_start_ms(date: &str, offset_min: i32) -> Option<i64> {
    let days = i64::from(day_number(date)?);
    Some(days * DAY_MS - i64::from(offset_min) * MINUTE_MS)
}

pub fn periods(now_ms: i64, offset_min: i32) -> Periods {
    let offset_ms = i64::from(offset_min) * MINUTE_MS;
    let day_num = now_ms.saturating_add(offset_ms).div_euclid(DAY_MS);
    let day_start = day_num * DAY_MS - offset_ms;
    let from_monday = (day_num + 3).rem_euclid(7);
    let week_start = (day_num - from_monday) * DAY_MS - offset_ms;
    Periods {
        now_ms,
        day_start,
        week_start,
    }
}

pub fn next_midnight_ms(now_ms: i64, offset_min: i32) -> i64 {
    periods(now_ms, offset_min).day_start + DAY_MS
}

pub fn cutoff_date_key(today: &str, keep_days: i32) -> String {
    shift_date(today, -(keep_days.max(1) - 1))
}

pub fn cutoff_ms(today: &str, keep_days: i32, offset_min: i32) -> i64 {
    let date = cutoff_date_key(today, keep_days);
    day_start_ms(&date, offset_min).unwrap_or(0)
}

pub fn parse_timestamp_ms(text: &str) -> Option<i64> {
    let text = text.trim();
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let bytes = text.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || !matches!(bytes[10], b'T' | b' ' | b't') {
        return None;
    }
    let year = i32::try_from(number(0..4)?).ok()?;
    let month = u32::try_from(number(5..7)?).ok()?;
    let day = u32::try_from(number(8..10)?).ok()?;
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month)
        || day < 1
        || day > month_len(year, month)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=60).contains(&second)
    {
        return None;
    }
    let mut rest = &text[19..];
    let mut millis = 0_i64;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.chars().take_while(char::is_ascii_digit).count();
        if digits == 0 {
            return None;
        }
        let first3: String = fraction[..digits].chars().chain("000".chars()).take(3).collect();
        millis = first3.parse::<i64>().ok()?;
        rest = &fraction[digits..];
    }
    let offset_minutes = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes().first().copied()? {
                b'+' => 1_i64,
                b'-' => -1_i64,
                _ => return None,
            };
            let tail = &rest[1..];
            let (hh, mm) = if tail.len() == 5 && tail.as_bytes()[2] == b':' {
                (&tail[..2], &tail[3..])
            } else if tail.len() == 4 {
                (&tail[..2], &tail[2..])
            } else {
                return None;
            };
            if !hh.bytes().all(|b| b.is_ascii_digit()) || !mm.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let h: i64 = hh.parse().ok()?;
            let m: i64 = mm.parse().ok()?;
            if h > 23 || m > 59 {
                return None;
            }
            sign * (h * 60 + m)
        }
    };
    let days = i64::from(from_civil(year, month, day));
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000 + millis)
}
