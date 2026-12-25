pub const DAY_MS: i64 = 86_400_000;
pub const MAX_ADD_AMOUNT: f64 = 1_000_000.0;
pub const MAX_WORKDAYS: i64 = 100_000;

pub fn is_leap_year(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

pub fn days_in_month(year: i32, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

pub fn days_from_civil(year: i32, month: u32, day: u32) -> i64 {
    let y = i64::from(year) - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u32;
    let m = month;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + i64::from(doe) - 719_468
}

pub fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u32;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let y = i64::from(yoe) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = (y + if m <= 2 { 1 } else { 0 }) as i32;
    (year, m, d)
}

pub fn civil_from_ms(at_ms: i64) -> (i32, u32, u32) {
    civil_from_days(at_ms.div_euclid(DAY_MS))
}

pub fn ms_from_civil(year: i32, month: u32, day: u32) -> i64 {
    days_from_civil(year, month, day) * DAY_MS
}

pub fn parse_date(text: &str) -> Option<i64> {
    let trimmed = text.trim();
    let mut parts = trimmed.split('-');
    let y_str = parts.next()?;
    let m_str = parts.next()?;
    let d_str = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if y_str.len() != 4 || !(1..=2).contains(&m_str.len()) || !(1..=2).contains(&d_str.len()) {
        return None;
    }
    if !y_str.bytes().all(|b| b.is_ascii_digit())
        || !m_str.bytes().all(|b| b.is_ascii_digit())
        || !d_str.bytes().all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let year: i32 = y_str.parse().ok()?;
    let month: u32 = m_str.parse().ok()?;
    let day: u32 = d_str.parse().ok()?;
    let max_day = days_in_month(year, month);
    if max_day == 0 || day == 0 || day > max_day {
        return None;
    }
    Some(ms_from_civil(year, month, day))
}

pub fn is_iso_date_literal(text: &str) -> bool {
    let trimmed = text.trim();
    if trimmed.len() != 10 {
        return false;
    }
    let bytes = trimmed.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return false;
    }
    let Some(ms) = parse_date(trimmed) else {
        return false;
    };
    let (year, _, _) = civil_from_ms(ms);
    (1900..=2199).contains(&year)
}

pub fn format_date(at_ms: i64) -> String {
    let (year, month, day) = civil_from_ms(at_ms);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn today_ms(local_ms: u64) -> i64 {
    let days = i64::try_from(local_ms / (DAY_MS as u64)).unwrap_or(0);
    days * DAY_MS
}

pub fn today_text(local_ms: u64) -> String {
    format_date(today_ms(local_ms))
}

pub fn format_timestamp_short(utc_ms: u64, offset_ms: i64) -> String {
    let local = i64::try_from(utc_ms).unwrap_or(0).saturating_add(offset_ms);
    let days = local.div_euclid(DAY_MS);
    let rem_ms = local.rem_euclid(DAY_MS);
    let (year, month, day) = civil_from_days(days);
    let hour = rem_ms / 3_600_000;
    let minute = (rem_ms % 3_600_000) / 60_000;
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}")
}

pub fn weekday_of(at_ms: i64) -> usize {
    let days = at_ms.div_euclid(DAY_MS);
    (days + 4).rem_euclid(7) as usize
}

pub fn weekday_key(weekday: usize) -> &'static str {
    match weekday % 7 {
        0 => "date.sun",
        1 => "date.mon",
        2 => "date.tue",
        3 => "date.wed",
        4 => "date.thu",
        5 => "date.fri",
        _ => "date.sat",
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DateSpan {
    pub days: i64,
    pub weeks: i64,
    pub rest_days: i64,
    pub workdays: i64,
    pub years: i64,
    pub months: i64,
    pub month_days: i64,
}

fn count_workdays(from_ms: i64, to_ms: i64) -> i64 {
    let total = (to_ms - from_ms) / DAY_MS;
    let full_weeks = total / 7;
    let mut count = full_weeks * 5;
    let start = weekday_of(from_ms);
    for step in 0..(total % 7) {
        let wd = (start + step as usize) % 7;
        if wd != 0 && wd != 6 {
            count += 1;
        }
    }
    count
}

pub fn add_days(at_ms: i64, days: i64) -> i64 {
    at_ms.saturating_add(days.saturating_mul(DAY_MS))
}

pub fn add_months(at_ms: i64, months: i64) -> i64 {
    let (year, month, day) = civil_from_ms(at_ms);
    let total_months = i64::from(year) * 12 + (i64::from(month) - 1) + months;
    let target_year = total_months.div_euclid(12) as i32;
    let target_month = (total_months.rem_euclid(12) + 1) as u32;
    let clamped_day = day.min(days_in_month(target_year, target_month));
    ms_from_civil(target_year, target_month, clamped_day)
}

pub fn add_workdays(at_ms: i64, workdays: i64) -> i64 {
    if workdays == 0 {
        return at_ms;
    }
    let step = if workdays > 0 { 1_i64 } else { -1_i64 };
    let total = workdays.unsigned_abs().min(MAX_WORKDAYS as u64) as i64;
    let full_weeks = (total - 1) / 5;
    let mut left = total - full_weeks * 5;
    let mut cursor = at_ms + full_weeks * 7 * step * DAY_MS;
    while left > 0 {
        cursor += step * DAY_MS;
        let wd = weekday_of(cursor);
        if wd != 0 && wd != 6 {
            left -= 1;
        }
    }
    cursor
}

pub fn date_span(a_ms: i64, b_ms: i64) -> DateSpan {
    let sign = if b_ms >= a_ms { 1 } else { -1 };
    let from = a_ms.min(b_ms);
    let to = a_ms.max(b_ms);
    let abs_days = (to - from) / DAY_MS;
    let (sy, sm, _) = civil_from_ms(from);
    let (ey, em, _) = civil_from_ms(to);
    let mut months = i64::from(ey - sy) * 12 + i64::from(em) - i64::from(sm);
    let mut anchor = add_months(from, months);
    if anchor > to {
        months -= 1;
        anchor = add_months(from, months);
    }
    DateSpan {
        days: sign * abs_days,
        weeks: abs_days / 7,
        rest_days: abs_days % 7,
        workdays: count_workdays(from, to),
        years: months / 12,
        months: months % 12,
        month_days: (to - anchor) / DAY_MS,
    }
}
