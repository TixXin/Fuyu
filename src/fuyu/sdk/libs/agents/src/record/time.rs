use serde_json::Value;

pub(crate) fn parse_timestamp_ms(value: &Value) -> Option<u64> {
    if let Some(ms) = value.as_u64() {
        return Some(ms);
    }
    parse_iso8601_ms(value.as_str()?)
}

pub(crate) fn parse_iso8601_ms(raw: &str) -> Option<u64> {
    let text = raw.trim();
    let bytes = text.as_bytes();
    if bytes.len() < 19
        || bytes[4] != b'-'
        || bytes[7] != b'-'
        || !matches!(bytes[10], b'T' | b't' | b' ')
        || bytes[13] != b':'
        || bytes[16] != b':'
    {
        return None;
    }
    let year: i64 = parse_digits(bytes.get(0..4)?)?;
    let month: i64 = parse_digits(bytes.get(5..7)?)?;
    let day: i64 = parse_digits(bytes.get(8..10)?)?;
    let hour: i64 = parse_digits(bytes.get(11..13)?)?;
    let minute: i64 = parse_digits(bytes.get(14..16)?)?;
    let second: i64 = parse_digits(bytes.get(17..19)?)?;
    if !(1970..=9999).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=days_in_month(year, month)).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = &bytes[19..];
    let mut millis: i64 = 0;
    if let Some(after_dot) = rest.strip_prefix(b".") {
        let count = after_dot.iter().take_while(|b| b.is_ascii_digit()).count();
        if count == 0 {
            return None;
        }
        let mut scale = 100i64;
        for &digit in after_dot.iter().take(count.min(3)) {
            millis += i64::from(digit - b'0') * scale;
            scale /= 10;
        }
        rest = &after_dot[count..];
    }
    let offset_minutes = parse_offset_minutes(rest)?;
    let days = days_from_epoch(year, month, day);
    let secs = days
        .checked_mul(86_400)?
        .checked_add(hour * 3_600 + minute * 60 + second)?
        .checked_sub(offset_minutes * 60)?;
    let total_ms = secs.checked_mul(1_000)?.checked_add(millis)?;
    u64::try_from(total_ms).ok()
}

fn parse_digits(bytes: &[u8]) -> Option<i64> {
    if bytes.is_empty() || !bytes.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut value = 0i64;
    for &byte in bytes {
        value = value.checked_mul(10)?.checked_add(i64::from(byte - b'0'))?;
    }
    Some(value)
}

fn parse_offset_minutes(rest: &[u8]) -> Option<i64> {
    if rest.is_empty() || matches!(rest, b"Z" | b"z") {
        return Some(0);
    }
    let sign = match *rest.first()? {
        b'+' => 1i64,
        b'-' => -1i64,
        _ => return None,
    };
    let tail = &rest[1..];
    let (oh, om) = match tail.len() {
        4 => (parse_digits(&tail[0..2])?, parse_digits(&tail[2..4])?),
        5 if tail[2] == b':' => (parse_digits(&tail[0..2])?, parse_digits(&tail[3..5])?),
        _ => return None,
    };
    if oh > 23 || om > 59 {
        return None;
    }
    Some(sign * (oh * 60 + om))
}

fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

fn days_in_month(year: i64, month: i64) -> i64 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

fn days_from_epoch(year: i64, month: i64, day: i64) -> i64 {
    let shifted_year = if month <= 2 { year - 1 } else { year };
    let era = shifted_year.div_euclid(400);
    let yoe = shifted_year - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
