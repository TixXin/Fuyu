use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, parse_date};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Written {
    Utc,
    Floating,
    Named(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stamp {
    pub wall: i64,
    pub zone: Written,
    pub date: bool,
}

pub struct Property {
    pub name: String,
    pub params: Vec<(String, String)>,
    pub value: String,
}

fn split_unquoted(written: &str, at: char) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut quoted = false;
    let mut from = 0;
    for (index, c) in written.char_indices() {
        if c == '"' {
            quoted = !quoted;
        } else if c == at && !quoted {
            parts.push(&written[from..index]);
            from = index + 1;
        }
    }
    parts.push(&written[from..]);
    parts
}

impl Property {
    pub fn parse(line: &str) -> Option<Self> {
        let mut quoted = false;
        let colon = line.char_indices().find_map(|(index, c)| {
            quoted ^= c == '"';
            (c == ':' && !quoted).then_some(index)
        })?;
        let mut head = split_unquoted(&line[..colon], ';').into_iter();
        let name = head.next()?.trim().to_ascii_uppercase();
        let params = head
            .filter_map(|part| part.split_once('='))
            .map(|(key, value)| (key.trim().to_ascii_uppercase(), value.trim().trim_matches('"').to_owned()))
            .collect();
        Some(Property { name, params, value: line[colon + 1..].to_owned() })
    }

    pub fn param(&self, key: &str) -> Option<&str> {
        self.params.iter().find(|(known, _)| known == key).map(|(_, value)| value.as_str())
    }
}

pub fn text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
        } else {
            match chars.next() {
                Some('n' | 'N') => out.push('\n'),
                Some(other) => out.push(other),
                None => {}
            }
        }
    }
    out.trim().to_owned()
}

pub fn time_of_day(written: &str) -> Option<i64> {
    if written.len() < 4 || !written.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let hour: i64 = written[0..2].parse().ok()?;
    let minute: i64 = written[2..4].parse().ok()?;
    let second: i64 = written.get(4..6).map_or(Some(0), |part| part.parse().ok())?;
    (hour < 24 && minute < 60 && second <= 60).then_some(hour * HOUR_MS + minute * MINUTE_MS + second * 1_000)
}

pub fn moment(written: &str) -> Option<(i64, bool, bool)> {
    let written = written.trim().to_ascii_uppercase();
    let (body, utc) = match written.strip_suffix('Z') {
        Some(body) => (body, true),
        None => (written.as_str(), false),
    };
    let (date, time) = match body.split_once('T') {
        Some((date, time)) => (date, Some(time)),
        None => (body, None),
    };
    let day = parse_date(date).filter(|_| !date.contains('-'))? * DAY_MS;
    match time {
        Some(time) => Some((day + time_of_day(time)?, utc, false)),
        None => Some((day, utc, true)),
    }
}

pub fn stamp(value: &str, property: &Property) -> Option<Stamp> {
    let (wall, utc, date) = moment(value)?;
    let date = date || property.param("VALUE").is_some_and(|kind| kind.eq_ignore_ascii_case("DATE"));
    let zone = if date {
        Written::Floating
    } else if utc {
        Written::Utc
    } else {
        match property.param("TZID") {
            Some(name) if !name.trim().is_empty() => Written::Named(name.trim().to_owned()),
            _ => Written::Floating,
        }
    };
    let wall = if date { wall.div_euclid(DAY_MS) * DAY_MS } else { wall };
    Some(Stamp { wall, zone, date })
}

pub fn duration(written: &str) -> Option<i64> {
    let written = written.trim().to_ascii_uppercase();
    let (sign, rest) = match written.strip_prefix('-') {
        Some(rest) => (-1, rest),
        None => (1, written.strip_prefix('+').unwrap_or(&written)),
    };
    let mut total: i64 = 0;
    let mut number: Option<i64> = None;
    for c in rest.strip_prefix('P')?.chars() {
        if let Some(digit) = c.to_digit(10) {
            number = Some(number.unwrap_or(0).checked_mul(10)?.checked_add(i64::from(digit))?);
            continue;
        }
        let unit = match c {
            'W' => 7 * DAY_MS,
            'D' => DAY_MS,
            'H' => HOUR_MS,
            'M' => MINUTE_MS,
            'S' => 1_000,
            'T' => continue,
            _ => return None,
        };
        total = total.checked_add(number.take()?.checked_mul(unit)?)?;
    }
    (total <= 36_525 * DAY_MS).then_some(sign * total)
}
