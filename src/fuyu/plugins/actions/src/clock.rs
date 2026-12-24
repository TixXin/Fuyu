pub const MINUTE: i64 = 60_000;
pub const HOUR: i64 = 60 * MINUTE;
pub const DAY: i64 = 24 * HOUR;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Civil {
    pub year: i64,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub minute: u32,
    pub second: u32,
    pub milli: u32,
}

pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let of_era = year.rem_euclid(400);
    let month = i64::from(month);
    let shifted = if month > 2 { month - 3 } else { month + 9 };
    let of_year = (153 * shifted + 2) / 5 + i64::from(day) - 1;
    let day_of_era = of_era * 365 + of_era / 4 - of_era / 100 + of_year;
    era * 146_097 + day_of_era - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let of_era = shifted.rem_euclid(146_097);
    let year_of_era = (of_era - of_era / 1460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * of_year + 2) / 153;
    let day = (of_year - (153 * shifted_month + 2) / 5 + 1) as u32;
    let month = if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 } as u32;
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

pub fn weekday(days: i64) -> u32 {
    (days + 4).rem_euclid(7) as u32
}

pub fn civil(utc_ms: i64, offset_min: i32) -> Civil {
    let local = utc_ms + i64::from(offset_min) * MINUTE;
    let days = local.div_euclid(DAY);
    let rest = local.rem_euclid(DAY);
    let (year, month, day) = civil_from_days(days);
    Civil {
        year,
        month,
        day,
        hour: (rest / HOUR) as u32,
        minute: (rest / MINUTE % 60) as u32,
        second: (rest / 1000 % 60) as u32,
        milli: (rest % 1000) as u32,
    }
}

pub fn date_text(utc_ms: i64, offset_min: i32) -> String {
    let at = civil(utc_ms, offset_min);
    format!("{:04}-{:02}-{:02}", at.year, at.month, at.day)
}

pub fn date_time_text(utc_ms: i64, offset_min: i32) -> String {
    let at = civil(utc_ms, offset_min);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", at.year, at.month, at.day, at.hour, at.minute, at.second)
}

pub fn iso_text(utc_ms: i64) -> String {
    let at = civil(utc_ms, 0);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{:03}Z", at.year, at.month, at.day, at.hour, at.minute, at.second, at.milli)
}

struct Cursor<'a>(&'a [u8]);

impl Cursor<'_> {
    fn number(&mut self, least: usize, most: usize) -> Option<i64> {
        let count = self.0.iter().take(most).take_while(|b| b.is_ascii_digit()).count();
        if count < least {
            return None;
        }
        let value = self.0[..count].iter().fold(0_i64, |value, b| value * 10 + i64::from(b - b'0'));
        self.0 = &self.0[count..];
        Some(value)
    }

    fn take(&mut self, any: &[u8]) -> Option<u8> {
        let first = *self.0.first()?;
        any.contains(&first).then(|| {
            self.0 = &self.0[1..];
            first
        })
    }

    fn word(&mut self) -> String {
        let count = self.0.iter().take_while(|b| b.is_ascii_alphabetic()).count();
        let word = String::from_utf8_lossy(&self.0[..count]).to_ascii_lowercase();
        self.0 = &self.0[count..];
        word
    }

    fn spaces(&mut self) {
        while self.take(b" \t,").is_some() {}
    }
}

fn zone(cursor: &mut Cursor) -> Option<Option<i64>> {
    if cursor.take(b"Zz").is_some() {
        return Some(Some(0));
    }
    let Some(sign) = cursor.take(b"+-") else { return Some(None) };
    let hours = cursor.number(2, 2)?;
    cursor.take(b":");
    let minutes = cursor.number(2, 2)?;
    (hours < 24 && minutes < 60).then(|| Some((hours * 60 + minutes) * if sign == b'-' { -1 } else { 1 }))
}

fn assemble(year: i64, month: i64, day: i64, clock: (i64, i64, i64, i64), offset: i64) -> Option<i64> {
    let month = u32::try_from(month).ok().filter(|month| (1..=12).contains(month))?;
    let day = u32::try_from(day).ok().filter(|day| (1..=31).contains(day))?;
    let (hour, minute, second, milli) = clock;
    let midnight = hour == 24 && minute == 0 && second == 0 && milli == 0;
    if (hour > 23 && !midnight) || minute > 59 || second > 59 {
        return None;
    }
    let days = days_from_civil(year, month, 1) + i64::from(day) - 1;
    Some(days * DAY + hour * HOUR + minute * MINUTE + second * 1000 + milli - offset * MINUTE)
}

fn time(cursor: &mut Cursor) -> Option<(i64, i64, i64, i64)> {
    let hour = cursor.number(1, 2)?;
    cursor.take(b":")?;
    let minute = cursor.number(2, 2)?;
    let mut second = 0;
    let mut milli = 0;
    if cursor.take(b":").is_some() {
        second = cursor.number(2, 2)?;
        if cursor.take(b".").is_some() {
            let before = cursor.0.len();
            let fraction = cursor.number(1, 9)?;
            let digits = (before - cursor.0.len()) as u32;
            milli = fraction * 1000 / 10_i64.pow(digits);
        }
    }
    Some((hour, minute, second, milli))
}

fn numeric(text: &str, offset_min: i32) -> Option<i64> {
    let mut cursor = Cursor(text.as_bytes());
    let year = cursor.number(4, 4)?;
    cursor.take(b"-/")?;
    let month = cursor.number(1, 2)?;
    cursor.take(b"-/")?;
    let day = cursor.number(1, 2)?;
    let mut clock = (0, 0, 0, 0);
    let mut written = None;
    if cursor.take(b" Tt").is_some() {
        clock = time(&mut cursor)?;
        cursor.take(b" ");
        written = zone(&mut cursor)?;
    }
    if !cursor.0.is_empty() {
        return None;
    }
    assemble(year, month, day, clock, written.unwrap_or(i64::from(offset_min)))
}

fn month_of(word: &str) -> Option<i64> {
    const MONTHS: [&str; 12] = ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"];
    let head = word.get(..3)?;
    MONTHS.iter().position(|month| *month == head).map(|at| at as i64 + 1)
}

fn worded(text: &str, offset_min: i32) -> Option<i64> {
    let mut cursor = Cursor(text.as_bytes());
    let mut first = cursor.word();
    if ["mon", "tue", "wed", "thu", "fri", "sat", "sun"].iter().any(|day| first.starts_with(day)) {
        cursor.spaces();
        first = cursor.word();
    }
    let (day, month) = match month_of(&first) {
        Some(month) => {
            cursor.spaces();
            (cursor.number(1, 2)?, month)
        }
        None => {
            let day = cursor.number(1, 2)?;
            cursor.spaces();
            (day, month_of(&cursor.word())?)
        }
    };
    cursor.spaces();
    let year = cursor.number(4, 4)?;
    cursor.spaces();
    let mut clock = (0, 0, 0, 0);
    if !cursor.0.is_empty() && cursor.0[0].is_ascii_digit() {
        clock = time(&mut cursor)?;
        cursor.spaces();
    }
    let gmt = matches!(cursor.word().as_str(), "gmt" | "utc");
    let written = zone(&mut cursor)?;
    cursor.spaces();
    if !cursor.0.is_empty() {
        return None;
    }
    assemble(year, month, day, clock, written.or(gmt.then_some(0)).unwrap_or(i64::from(offset_min)))
}

pub fn read_date(text: &str, offset_min: i32) -> Option<i64> {
    numeric(text, offset_min).or_else(|| worded(text, offset_min))
}
