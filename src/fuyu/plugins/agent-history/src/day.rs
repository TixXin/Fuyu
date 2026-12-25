const DAY_MS: i64 = 86_400_000;
const HOUR_MS: i64 = 3_600_000;
const MINUTE_MS: i64 = 60_000;

fn from_civil(year: i32, month: u32, day: u32) -> i32 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let shifted = i32::try_from((month + 9) % 12).unwrap_or(0);
    let of_year = (153 * shifted + 2) / 5 + i32::try_from(day).unwrap_or(1) - 1;
    era * 146_097 + of_era * 365 + of_era / 4 - of_era / 100 + of_year - 719_468
}

fn to_civil(number: i32) -> (i32, u32, u32) {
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
        && bytes.iter().enumerate().all(|(at, byte)| if at == 4 || at == 7 { *byte == b'-' } else { byte.is_ascii_digit() });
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

pub fn parse_day_file(name: &str) -> Option<&str> {
    let stem = name.strip_suffix(".jsonl")?;
    valid(stem).then_some(stem)
}

pub fn add_days(date: &str, days: i32) -> String {
    number(date).map_or_else(|| date.to_owned(), |number| format(number.saturating_add(days)))
}

pub fn day_key(utc_ms: u64, offset_min: i32) -> String {
    let local = i64::try_from(utc_ms).unwrap_or(i64::MAX).saturating_add(i64::from(offset_min) * MINUTE_MS);
    format(i32::try_from(local.div_euclid(DAY_MS)).unwrap_or(0))
}

pub fn days_before(utc_ms: u64, offset_min: i32, days: u32) -> String {
    let today = day_key(utc_ms, offset_min);
    add_days(&today, -i32::try_from(days).unwrap_or(i32::MAX))
}

pub fn cutoff_day(utc_ms: u64, offset_min: i32, retention_days: u32) -> String {
    if retention_days == 0 {
        return "9999-99-99".to_owned();
    }
    days_before(utc_ms, offset_min, retention_days.saturating_sub(1))
}

pub fn clock_hm(utc_ms: u64, offset_min: i32) -> String {
    let local = i64::try_from(utc_ms).unwrap_or(0).saturating_add(i64::from(offset_min) * MINUTE_MS);
    let in_day = local.rem_euclid(DAY_MS);
    let hours = in_day / HOUR_MS;
    let minutes = (in_day % HOUR_MS) / MINUTE_MS;
    format!("{hours:02}:{minutes:02}")
}

pub fn next_midnight_utc_ms(utc_ms: u64, offset_min: i32) -> i64 {
    let offset = i64::from(offset_min) * MINUTE_MS;
    let now = i64::try_from(utc_ms).unwrap_or(0);
    let local = now.saturating_add(offset);
    let passed = local.rem_euclid(DAY_MS);
    let left = DAY_MS - passed;
    now.saturating_add(left)
}
