use crate::civil::{DAY_MS, add_months, civil_from_days, days_from_civil, month_len, nth_weekday, weekday};

const MAX_STEPS: u32 = 200_000;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Freq {
    Sub(i64),
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

pub struct Rule {
    freq: Freq,
    interval: i64,
    count: Option<u32>,
    months: Vec<u32>,
    month_days: Vec<i64>,
    year_days: Vec<i64>,
    days: Vec<(i64, u32)>,
    positions: Vec<i64>,
    week_start: u32,
}

fn day_name(name: &str) -> Option<u32> {
    ["MO", "TU", "WE", "TH", "FR", "SA", "SU"].iter().position(|known| *known == name).map(|at| at as u32)
}

fn numbers<T: std::str::FromStr>(value: &str) -> Option<Vec<T>> {
    value.split(',').map(|part| part.trim().parse().ok()).collect()
}

impl Rule {
    pub fn parse(written: &str) -> Option<Self> {
        let mut rule = Rule {
            freq: Freq::Daily,
            interval: 1,
            count: None,
            months: Vec::new(),
            month_days: Vec::new(),
            year_days: Vec::new(),
            days: Vec::new(),
            positions: Vec::new(),
            week_start: 0,
        };
        let mut freq = None;
        for part in written.split(';').filter(|part| !part.trim().is_empty()) {
            let (key, value) = part.split_once('=')?;
            let value = value.trim().to_ascii_uppercase();
            match key.trim().to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match value.as_str() {
                        "SECONDLY" => Freq::Sub(1_000),
                        "MINUTELY" => Freq::Sub(60_000),
                        "HOURLY" => Freq::Sub(3_600_000),
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        "YEARLY" => Freq::Yearly,
                        _ => return None,
                    });
                }
                "INTERVAL" => rule.interval = value.parse().ok().filter(|n| (1..=100_000).contains(n))?,
                "COUNT" => rule.count = Some(value.parse().ok()?),
                "BYMONTH" => rule.months = numbers(&value)?,
                "BYMONTHDAY" => rule.month_days = numbers(&value)?,
                "BYYEARDAY" => rule.year_days = numbers(&value)?,
                "BYSETPOS" => rule.positions = numbers(&value)?,
                "WKST" => rule.week_start = day_name(&value)?,
                "BYDAY" => {
                    for part in value.split(',') {
                        let part = part.trim();
                        let split = part.len().checked_sub(2)?;
                        let name = day_name(part.get(split..)?)?;
                        let ordinal = match part.get(..split)? {
                            "" => 0,
                            number => number.parse().ok()?,
                        };
                        rule.days.push((ordinal, name));
                    }
                }
                "UNTIL" => {}
                "BYHOUR" | "BYMINUTE" | "BYSECOND" | "BYWEEKNO" => return None,
                _ => {}
            }
        }
        rule.freq = freq?;
        Some(rule)
    }

    fn month_matches(&self, day: i64) -> bool {
        self.months.is_empty() || self.months.contains(&civil_from_days(day).1)
    }

    fn month_day_matches(&self, day: i64) -> bool {
        let (year, month, date) = civil_from_days(day);
        let len = i64::from(month_len(year, month));
        self.month_days.is_empty()
            || self.month_days.iter().any(|wanted| if *wanted > 0 { *wanted == i64::from(date) } else { len + wanted + 1 == i64::from(date) })
    }

    fn weekday_matches(&self, day: i64) -> bool {
        self.days.is_empty() || self.days.iter().any(|(_, wanted)| *wanted == weekday(day))
    }

    fn within(&self, first: i64, len: i64, start_date: u32, out: &mut Vec<i64>) {
        if !self.days.is_empty() {
            for (ordinal, wanted) in &self.days {
                if *ordinal == 0 {
                    out.extend((first..first + len).filter(|day| weekday(*day) == *wanted));
                } else {
                    out.extend(nth_weekday(first, len, *wanted, *ordinal));
                }
            }
            out.retain(|day| self.month_day_matches(*day));
        } else if !self.month_days.is_empty() {
            out.extend((first..first + len).filter(|day| self.month_day_matches(*day)));
        } else if i64::from(start_date) <= len {
            out.push(first + i64::from(start_date) - 1);
        }
    }

    fn period(&self, start: i64, step: i64, out: &mut Vec<i64>) -> i64 {
        let (year, month, date) = civil_from_days(start);
        match self.freq {
            Freq::Sub(_) | Freq::Daily => {
                let day = start + step * self.interval;
                if self.month_matches(day) && self.month_day_matches(day) && self.weekday_matches(day) {
                    out.push(day);
                }
                day
            }
            Freq::Weekly => {
                let week = start - i64::from((weekday(start) + 7 - self.week_start) % 7) + step * self.interval * 7;
                out.extend((week..week + 7).filter(|day| {
                    let wanted = if self.days.is_empty() { weekday(*day) == weekday(start) } else { self.weekday_matches(*day) };
                    wanted && self.month_matches(*day)
                }));
                week
            }
            Freq::Monthly => {
                let (year, month) = add_months(year, month, step * self.interval);
                let first = days_from_civil(year, month, 1);
                if self.month_matches(first) {
                    self.within(first, i64::from(month_len(year, month)), date, out);
                }
                first
            }
            Freq::Yearly => {
                let year = year + (step * self.interval).min(10_000) as i32;
                let first = days_from_civil(year, 1, 1);
                let len = days_from_civil(year + 1, 1, 1) - first;
                if !self.year_days.is_empty() {
                    out.extend(self.year_days.iter().map(|n| if *n > 0 { first + n - 1 } else { first + len + n }));
                    out.retain(|day| self.month_matches(*day) && self.weekday_matches(*day));
                } else if !self.months.is_empty() {
                    for month in &self.months {
                        if (1..=12).contains(month) {
                            self.within(days_from_civil(year, *month, 1), i64::from(month_len(year, *month)), date, out);
                        }
                    }
                } else if !self.days.is_empty() {
                    self.within(first, len, date, out);
                } else if !self.month_days.is_empty() {
                    self.within(days_from_civil(year, month, 1), i64::from(month_len(year, month)), date, out);
                } else if date <= month_len(year, month) {
                    out.push(days_from_civil(year, month, date));
                }
                first
            }
        }
    }

    pub fn expand(&self, start: i64, from: i64, to: i64, limit: usize, keep: impl Fn(i64) -> bool) -> Vec<i64> {
        let start_day = start.div_euclid(DAY_MS);
        let time = start - start_day * DAY_MS;
        let mut found = Vec::new();
        let mut seen = 0u32;
        let mut days = Vec::new();
        let mut give = |at: i64, found: &mut Vec<i64>| {
            if !keep(at) || at > to || self.count.is_some_and(|count| seen >= count) {
                return false;
            }
            seen += 1;
            if at >= from {
                found.push(at);
            }
            found.len() < limit
        };
        if let Freq::Sub(unit) = self.freq {
            let every = unit * self.interval;
            let skip = if self.count.is_none() { ((from - start) / every).max(0) } else { 0 };
            for step in (skip..).take(MAX_STEPS as usize) {
                let at = start + step * every;
                let day = at.div_euclid(DAY_MS);
                if !(self.month_matches(day) && self.month_day_matches(day) && self.weekday_matches(day)) {
                    if at > to {
                        break;
                    }
                    continue;
                }
                if !give(at, &mut found) {
                    break;
                }
            }
            return found;
        }
        if !give(start, &mut found) {
            return found;
        }
        for step in 0..i64::from(MAX_STEPS) {
            days.clear();
            let reached = self.period(start_day, step, &mut days);
            days.sort_unstable();
            days.dedup();
            if !self.positions.is_empty() {
                let len = days.len() as i64;
                let mut picked: Vec<i64> = self
                    .positions
                    .iter()
                    .map(|position| if *position > 0 { position - 1 } else { len + position })
                    .filter_map(|at| usize::try_from(at).ok().and_then(|at| days.get(at).copied()))
                    .collect();
                picked.sort_unstable();
                picked.dedup();
                days = picked;
            }
            for day in &days {
                let at = day * DAY_MS + time;
                if at > start && !give(at, &mut found) {
                    return found;
                }
            }
            if reached * DAY_MS > to {
                break;
            }
        }
        found
    }
}
