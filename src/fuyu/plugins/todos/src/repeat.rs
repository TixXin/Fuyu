use std::collections::BTreeMap;

use crate::day;
use crate::item::{Repeat, RepeatKind};

const FAR: i32 = 800;

pub type Marks = BTreeMap<String, bool>;

pub fn normalize(mut repeat: Repeat) -> Repeat {
    repeat.interval = repeat.interval.map(|interval| interval.clamp(1, 365)).filter(|interval| *interval > 1);
    repeat.remaining = repeat.remaining.map(|remaining| remaining.clamp(1, 999));
    if repeat.kind == RepeatKind::Weekly {
        repeat.weekdays.retain(|weekday| (1..=7).contains(weekday));
        repeat.weekdays.sort_unstable();
        repeat.weekdays.dedup();
    } else {
        repeat.weekdays.clear();
    }
    let month_day = repeat.month_day.filter(|day| (1..=31).contains(day));
    let month = repeat.month.filter(|month| (1..=12).contains(month));
    let anchor = match repeat.kind {
        RepeatKind::Monthly => (None, month_day),
        RepeatKind::Yearly => {
            let longest = [31, 29, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
            let fits = month.zip(month_day).filter(|(month, day)| *day <= longest[*month as usize - 1]);
            (fits.map(|pair| pair.0), fits.map(|pair| pair.1))
        }
        RepeatKind::LunarYearly => {
            let fits = month.zip(month_day).filter(|(_, day)| *day <= 30);
            (fits.map(|pair| pair.0), fits.map(|pair| pair.1))
        }
        _ => (None, None),
    };
    (repeat.month, repeat.month_day) = anchor;
    repeat
}

pub fn step(repeat: &Repeat) -> Option<Repeat> {
    match repeat.remaining {
        Some(remaining) if remaining <= 1 => None,
        Some(remaining) => Some(Repeat { remaining: Some(remaining - 1), ..repeat.clone() }),
        None => Some(repeat.clone()),
    }
}

fn add_months(year: i32, month: u32, months: u32) -> (i32, u32) {
    let total = year * 12 + i32::try_from(month + months).unwrap_or(1) - 1;
    (total.div_euclid(12), u32::try_from(total.rem_euclid(12) + 1).unwrap_or(1))
}

fn is_workday(date: &str, marks: &Marks) -> bool {
    marks.get(date).map_or_else(|| day::weekday(date) <= 5, |off| !off)
}

pub fn next(from: &str, repeat: &Repeat, marks: &Marks) -> Option<String> {
    let (year, month, number) = day::parts(from)?;
    let every = repeat.every();
    let whole = i32::try_from(every).ok()?;
    match repeat.kind {
        RepeatKind::Daily => Some(day::add(from, whole)),
        RepeatKind::Workdays => {
            let mut date = from.to_owned();
            let mut left = every;
            for _ in 0..FAR.saturating_mul(whole.min(365)) {
                date = day::add(&date, 1);
                if is_workday(&date, marks) {
                    left -= 1;
                    if left == 0 {
                        return Some(date);
                    }
                }
            }
            None
        }
        RepeatKind::Weekly => {
            let Some(&first) = repeat.weekdays.first() else {
                return Some(day::add(from, 7 * whole));
            };
            let today = day::weekday(from);
            Some(match repeat.weekdays.iter().find(|weekday| **weekday > today) {
                Some(&later) => day::add(from, i32::from(later - today)),
                None => day::add(from, 1 - i32::from(today) + 7 * whole + i32::from(first) - 1),
            })
        }
        RepeatKind::Monthly => {
            if let Some(anchor) = repeat.month_day {
                let here = day::of(year, month, anchor);
                if here.as_str() > from {
                    return Some(here);
                }
            }
            let (year, month) = add_months(year, month, every);
            Some(day::of(year, month, repeat.month_day.unwrap_or(number)))
        }
        RepeatKind::Yearly => {
            if let Some((anchor_month, anchor_day)) = repeat.month.zip(repeat.month_day) {
                let here = day::of(year, anchor_month, anchor_day);
                if here.as_str() > from {
                    return Some(here);
                }
            }
            let year = year + whole;
            Some(day::of(year, repeat.month.unwrap_or(month), repeat.month_day.unwrap_or(number)))
        }
        RepeatKind::LunarYearly => None,
    }
}

pub fn align(date: &str, repeat: &Repeat, marks: &Marks) -> String {
    if repeat.weekdays.is_empty() && repeat.month_day.is_none() {
        return date.to_owned();
    }
    let anchor = Repeat { interval: None, remaining: None, ..repeat.clone() };
    next(&day::add(date, -1), &anchor, marks).unwrap_or_else(|| date.to_owned())
}
