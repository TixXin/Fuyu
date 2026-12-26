use serde::{Deserialize, Serialize};

pub const MIN_MS: u64 = 1_000;
pub const MAX_MS: u64 = 24 * 60 * 60 * 1_000;
pub const EXTEND_MS: u64 = 5 * 60 * 1_000;
pub const MAX_TIMERS: usize = 12;
pub const MAX_RECENTS: usize = 4;
pub const PRESET_MINUTES: [u64; 6] = [1, 3, 5, 10, 15, 25];

const UNITS: [(u64, &[&str]); 3] = [
    (3_600_000, &["h", "hr", "hrs", "hour", "hours", "小时", "时", "個小時", "个小时"]),
    (60_000, &["m", "min", "mins", "minute", "minutes", "分", "分钟", "分鐘"]),
    (1_000, &["s", "sec", "secs", "second", "seconds", "秒", "秒钟"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Countdown,
    Stopwatch,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Timer {
    pub id: String,
    pub kind: Kind,
    pub duration_ms: u64,
    pub elapsed_ms: u64,
    pub running_since: Option<u64>,
    pub ringing: bool,
}

impl Timer {
    pub fn countdown(id: String, duration_ms: u64, now: u64) -> Self {
        Self { id, kind: Kind::Countdown, duration_ms, elapsed_ms: 0, running_since: Some(now), ringing: false }
    }

    pub fn stopwatch(id: String, now: u64) -> Self {
        Self { id, kind: Kind::Stopwatch, duration_ms: 0, elapsed_ms: 0, running_since: Some(now), ringing: false }
    }

    pub fn elapsed(&self, now: u64) -> u64 {
        self.elapsed_ms + self.running_since.map_or(0, |since| now.saturating_sub(since))
    }

    pub fn remaining(&self, now: u64) -> u64 {
        self.duration_ms.saturating_sub(self.elapsed(now))
    }

    pub fn pause(&mut self, now: u64) {
        if self.running_since.is_some() {
            let elapsed = self.elapsed(now);
            self.elapsed_ms = if self.kind == Kind::Countdown { elapsed.min(self.duration_ms) } else { elapsed };
            self.running_since = None;
        }
    }

    pub fn resume(&mut self, now: u64) {
        if self.running_since.is_none() && !self.ringing {
            self.running_since = Some(now);
        }
    }

    pub fn extend(&mut self, now: u64) {
        let elapsed = self.elapsed(now).min(self.duration_ms);
        self.duration_ms = (elapsed + EXTEND_MS).min(MAX_MS);
        self.elapsed_ms = elapsed;
        self.running_since = Some(now);
        self.ringing = false;
    }

    pub fn ring(&mut self) {
        self.elapsed_ms = self.duration_ms;
        self.running_since = None;
        self.ringing = true;
    }
}

pub fn shown(timers: &[Timer], now: u64) -> Option<&Timer> {
    let running = |timer: &&Timer| timer.running_since.is_some();
    timers
        .iter()
        .find(|timer| timer.ringing)
        .or_else(|| timers.iter().filter(running).filter(|timer| timer.kind == Kind::Countdown).min_by_key(|timer| timer.remaining(now)))
        .or_else(|| timers.iter().find(running))
}

pub fn remember(recents: &mut Vec<u64>, duration_ms: u64) {
    if duration_ms < 60_000 || !duration_ms.is_multiple_of(60_000) {
        return;
    }
    let minutes = duration_ms / 60_000;
    recents.retain(|known| *known != minutes);
    recents.insert(0, minutes);
    recents.truncate(MAX_RECENTS);
}

pub fn clock_text(ms: u64) -> String {
    let total = ms.div_ceil(1_000);
    let (hours, minutes, seconds) = (total / 3_600, total % 3_600 / 60, total % 60);
    if hours > 0 { format!("{hours}:{minutes:02}:{seconds:02}") } else { format!("{minutes:02}:{seconds:02}") }
}

pub fn parse_duration(text: &str) -> Option<u64> {
    let input: String = text.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    let total = if input.contains(':') {
        clock_form(&input)?
    } else if let Some(minutes) = number(&input) {
        minutes * 60_000.0
    } else {
        with_units(&input)?
    };
    let total = total.round();
    (total >= MIN_MS as f64 && total <= MAX_MS as f64).then_some(total as u64)
}

fn clock_form(input: &str) -> Option<f64> {
    let parts: Vec<&str> = input.split(':').collect();
    if !(2..=3).contains(&parts.len()) {
        return None;
    }
    let mut values = [0_u32; 3];
    for (at, (part, value)) in parts.iter().zip(&mut values).enumerate() {
        let longest = if at == 0 { 3 } else { 2 };
        if part.is_empty() || part.len() > longest || !part.bytes().all(|byte| byte.is_ascii_digit()) {
            return None;
        }
        *value = part.parse().ok()?;
        if at > 0 && *value > 59 {
            return None;
        }
    }
    let [first, second, third] = values.map(f64::from);
    Some(if parts.len() == 2 { first * 60_000.0 + second * 1_000.0 } else { first * 3_600_000.0 + second * 60_000.0 + third * 1_000.0 })
}

fn number(text: &str) -> Option<f64> {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    let good = match text.split_once('.') {
        Some((whole, fraction)) => digits(whole) && digits(fraction),
        None => digits(text),
    };
    if good { text.parse().ok() } else { None }
}

fn with_units(mut input: &str) -> Option<f64> {
    let mut total = 0.0;
    let mut parts = 0;
    while !input.is_empty() {
        let split = input.find(|c: char| !(c.is_ascii_digit() || c == '.'))?;
        let amount = number(&input[..split])?;
        input = &input[split..];
        let end = input.find(|c: char| !(c.is_ascii_lowercase() || ('\u{4e00}'..='\u{9fff}').contains(&c))).unwrap_or(input.len());
        let (unit, rest) = input.split_at(end);
        let ms = UNITS.iter().find(|(_, names)| names.contains(&unit))?.0;
        total += amount * ms as f64;
        parts += 1;
        input = rest;
    }
    (parts > 0).then_some(total)
}
