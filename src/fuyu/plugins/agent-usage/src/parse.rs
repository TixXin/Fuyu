use fuyu_contracts_ai::usage::{Usage, Window};
use serde_json::Value;

pub fn iso_ms(text: &str) -> Option<i64> {
    let number = |range: std::ops::Range<usize>| text.get(range)?.parse::<i64>().ok();
    let bytes = text.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-' || !matches!(bytes[10], b'T' | b' ')
    {
        return None;
    }
    let (year, month, day) = (number(0..4)?, number(5..7)?, number(8..10)?);
    let (hour, minute, second) = (number(11..13)?, number(14..16)?, number(17..19)?);
    if !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || hour > 23
        || minute > 59
        || second > 60
    {
        return None;
    }
    let mut rest = text.get(19..)?;
    let mut millis = 0;
    if let Some(fraction) = rest.strip_prefix('.') {
        let digits = fraction.chars().take_while(char::is_ascii_digit).count();
        let first3: String = fraction[..digits]
            .chars()
            .chain("000".chars())
            .take(3)
            .collect();
        millis = first3.parse::<i64>().ok()?;
        rest = &fraction[digits..];
    }
    let offset_minutes = match rest {
        "" | "Z" | "z" => 0,
        _ => {
            let sign = match rest.as_bytes()[0] {
                b'+' => 1,
                b'-' => -1,
                _ => return None,
            };
            let digits: String = rest
                .get(1..)?
                .chars()
                .filter(char::is_ascii_digit)
                .collect();
            if digits.len() != 4 {
                return None;
            }
            sign * (digits[..2].parse::<i64>().ok()? * 60 + digits[2..].parse::<i64>().ok()?)
        }
    };
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    let days = era * 146_097 + doe - 719_468;
    let seconds = days * 86_400 + hour * 3_600 + minute * 60 + second - offset_minutes * 60;
    Some(seconds * 1_000 + millis)
}

pub fn moment(value: &Value) -> Option<i64> {
    if let Some(text) = value.as_str() {
        return iso_ms(text).or_else(|| text.trim().parse::<f64>().ok().and_then(epoch));
    }
    value.as_f64().and_then(epoch)
}

fn epoch(number: f64) -> Option<i64> {
    let valid = number.is_finite() && number > 0.0 && number < 1e16;
    valid.then(|| {
        if number > 1e12 {
            number
        } else {
            number * 1000.0
        }
        .round() as i64
    })
}

pub fn percent(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .filter(|used| used.is_finite() && *used >= 0.0)
        .map(|used| used.min(100.0))
}

pub fn text(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

pub fn capitalized(value: &Value) -> Option<String> {
    let text = text(value)?;
    let mut letters = text.chars();
    let first = letters.next()?;
    Some(first.to_uppercase().chain(letters).collect())
}

pub fn window(name: &str, used: f64, resets_at_ms: Option<i64>) -> Window {
    Window::new().with_name(name.to_owned()).with_used(used).with_resets_at_ms(resets_at_ms)
}

pub fn has_windows(usage: &Usage) -> bool {
    usage.five_hour.is_some() || usage.seven_day.is_some() || !usage.models.is_empty()
}

pub fn newest(first: Option<Usage>, second: Option<Usage>) -> Option<Usage> {
    match (first, second) {
        (Some(first), Some(second)) => Some(if second.updated_ms > first.updated_ms {
            second
        } else {
            first
        }),
        (first, second) => first.or(second),
    }
}

pub fn fixed(value: f64, places: usize) -> String {
    let scale = 10u64.pow(places as u32);
    let size = value.abs();
    let mut whole = size.trunc() as u64;
    let mut part = ((size - size.trunc()) * scale as f64).round_ties_even() as u64;
    if part >= scale {
        whole += 1;
        part -= scale;
    }
    let sign = if value.is_sign_negative() { "-" } else { "" };
    format!("{sign}{whole}.{part:0places$}")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_fixed_number_reads_like_the_standard_one() {
        for value in [0.0, -0.0, 0.125, 0.135, 1.005, 2.5, 12.3456, -7.891, 0.999999999999, 99.995, 1234567.891, -0.0000001, 100.0] {
            for places in [2, 9] {
                assert_eq!(super::fixed(value, places), format!("{value:.places$}"), "{value} {places}");
            }
        }
    }
}
