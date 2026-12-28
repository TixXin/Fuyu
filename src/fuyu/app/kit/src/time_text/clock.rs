use std::time::Duration;

use jiff::{Timestamp, tz::TimeZone};

use super::system;
use crate::words::{Lang, Word};

#[derive(Clone, Debug, PartialEq)]
pub enum Clock {
    Countdown(u64),
    Elapsed(u64),
    Ago(u64),
    At { at: u64, zone: Option<gpui::SharedString> },
    Now { zone: Option<gpui::SharedString> },
    Held(u64),
}

#[derive(Debug, PartialEq)]
pub(crate) struct Reading {
    pub text: String,
    pub next: Option<Duration>,
}

const SECOND: u64 = 1000;
const MINUTE: u64 = 60 * SECOND;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
const LONGEST: u64 = 365 * DAY;
const WIDER: [u64; 3] = [HOUR, 10 * HOUR, DAY];

impl Clock {
    pub(crate) fn read(&self, now: u64, lang: Lang, zone: &TimeZone) -> Reading {
        match self {
            Self::Countdown(until) => {
                let left = until.saturating_sub(now);
                let seconds = left.div_ceil(SECOND);
                let shown = length(seconds, lang);
                let kept = if seconds >= DAY / SECOND { seconds / 3600 * 3600 } else { seconds };
                let next = (left > 0).then(|| left - (kept - 1) * SECOND);
                Reading { text: shown, next: next.map(Duration::from_millis) }
            }
            Self::Elapsed(from) => {
                let gone = now.saturating_sub(*from);
                let step = if gone >= DAY { HOUR } else { SECOND };
                let next = if now < *from { *from - now } else { step - gone % step };
                Reading { text: length(gone / SECOND, lang), next: Some(Duration::from_millis(next)) }
            }
            Self::Ago(at) => ago(*at, now, lang, zone),
            Self::At { at, zone: own } => Reading { text: hour_minute(*at, lang, &named(own.as_deref(), zone)), next: None },
            Self::Now { zone: own } => Reading { text: hour_minute(now, lang, &named(own.as_deref(), zone)), next: Some(Duration::from_millis(MINUTE - now % MINUTE)) },
            Self::Held(millis) => Reading { text: length(millis / SECOND, lang), next: None },
        }
    }

    pub(crate) fn follows_system(&self, now: u64) -> bool {
        match self {
            Self::At { .. } | Self::Now { .. } => true,
            Self::Ago(at) => now.saturating_sub(*at) >= 7 * DAY,
            _ => false,
        }
    }

    pub(crate) fn resized_in(&self, now: u64, lang: Lang, zone: &TimeZone) -> Option<Duration> {
        let wait = match self {
            Self::Countdown(until) if until.saturating_sub(now) <= DAY - SECOND => {
                let left = until.saturating_sub(now);
                let edge = WIDER.into_iter().rev().find(|edge| left > edge - SECOND)?;
                left + SECOND - edge
            }
            Self::Elapsed(from) if now.saturating_sub(*from) < DAY => {
                let gone = now.saturating_sub(*from);
                let edge = WIDER.into_iter().find(|edge| gone < *edge)?;
                from + edge - now
            }
            Self::Now { .. } => return None,
            _ => return self.read(now, lang, zone).next,
        };
        Some(Duration::from_millis(wait))
    }
}

pub(crate) fn named(name: Option<&str>, other: &TimeZone) -> TimeZone {
    name.filter(|name| !name.is_empty()).and_then(|name| TimeZone::get(name).ok()).unwrap_or_else(|| other.clone())
}

pub(crate) fn length(seconds: u64, lang: Lang) -> String {
    let (days, hours, minutes) = (seconds / 86_400, seconds / 3600 % 24, seconds / 60 % 60);
    if days > 0 {
        return match (lang, hours) {
            (Lang::Zh, 0) => format!("{days} 天"),
            (Lang::Zh, _) => format!("{days} 天 {hours} 小时"),
            (Lang::En, 0) => format!("{days}d"),
            (Lang::En, _) => format!("{days}d {hours}h"),
        };
    }
    if hours > 0 { format!("{hours}:{minutes:02}:{:02}", seconds % 60) } else { format!("{minutes:02}:{:02}", seconds % 60) }
}

fn ago(at: u64, now: u64, lang: Lang, zone: &TimeZone) -> Reading {
    let gone = now.saturating_sub(at);
    let wait = |step: u64| Some(Duration::from_millis(step - gone % step));
    let word = |count: u64, zh: &str, en: &str| match lang {
        Lang::Zh => format!("{count} {zh}前"),
        Lang::En => format!("{count}{en} ago"),
    };
    match gone {
        0..MINUTE => Reading { text: Word::JustNow.text(lang).to_owned(), next: Some(Duration::from_millis(MINUTE - gone + at.saturating_sub(now))) },
        MINUTE..HOUR => Reading { text: word(gone / MINUTE, "分钟", "m"), next: wait(MINUTE) },
        HOUR..DAY => Reading { text: word(gone / HOUR, "小时", "h"), next: wait(HOUR) },
        _ if gone < 7 * DAY => Reading { text: word(gone / DAY, "天", "d"), next: wait(HOUR) },
        _ => Reading { text: date(at, now, lang, zone), next: None },
    }
}

fn local(at: u64, zone: &TimeZone) -> Option<jiff::ZonedDateTime> {
    let at = Timestamp::from_millisecond(i64::try_from(at).ok()?).ok()?;
    Some(at.to_zoned_datetime(zone.clone()))
}

fn date(at: u64, now: u64, lang: Lang, zone: &TimeZone) -> String {
    let (Some(at), Some(now)) = (local(at, zone), local(now, zone)) else {
        return "—".to_owned();
    };
    let same_year = at.year() == now.year();
    match (lang, same_year) {
        (Lang::Zh, true) => format!("{}月{}日", at.month(), at.day()),
        (Lang::Zh, false) => format!("{}年{}月{}日", at.year(), at.month(), at.day()),
        (Lang::En, true) => at.strftime("%b %-d").to_string(),
        (Lang::En, false) => at.strftime("%b %-d, %Y").to_string(),
    }
}

pub(crate) fn hour_minute(at: u64, lang: Lang, zone: &TimeZone) -> String {
    local(at, zone).map_or_else(|| "—".to_owned(), |at| face(at.hour(), at.minute(), system::hour12(), lang))
}

fn face(hour: i8, minute: i8, hour12: bool, lang: Lang) -> String {
    if !hour12 {
        return format!("{hour:02}:{minute:02}");
    }
    let (late, shown) = (hour >= 12, (hour + 11) % 12 + 1);
    match lang {
        Lang::Zh => format!("{} {shown}:{minute:02}", if late { "下午" } else { "上午" }),
        Lang::En => format!("{shown}:{minute:02} {}", if late { "PM" } else { "AM" }),
    }
}

pub(crate) fn day_number(at: u64, zone: &TimeZone) -> i32 {
    local(at, zone).map_or(0, |at| (at.date() - jiff::civil::date(1970, 1, 1)).get_days())
}

pub(crate) fn day_name(at: u64, now: u64, lang: Lang, zone: &TimeZone) -> String {
    let word = match day_number(at, zone) - day_number(now, zone) {
        -1 => Some(Word::Yesterday),
        0 => Some(Word::Today),
        1 => Some(Word::Tomorrow),
        _ => None,
    };
    let Some(there) = local(at, zone) else {
        return "—".to_owned();
    };
    let week = match lang {
        Lang::Zh => format!("周{}", ["一", "二", "三", "四", "五", "六", "日"][usize::try_from(there.weekday().to_monday_zero_offset()).unwrap_or_default().min(6)]),
        Lang::En => there.strftime("%a").to_string(),
    };
    let date = date(at, now, lang, zone);
    let whole = if lang == Lang::Zh { format!("{date} {week}") } else { format!("{week}, {date}") };
    word.map_or(whole.clone(), |word| format!("{} · {whole}", word.text(lang)))
}

pub(crate) fn capped(wait: Duration) -> Duration {
    wait.min(Duration::from_millis(LONGEST))
}

#[cfg(test)]
mod tests;
