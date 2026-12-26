use std::time::Duration;

use jiff::tz::TimeZone;

use crate::time_text::clock::day_number;

use super::Moment;

const MINUTE: u64 = 60_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Item {
    Day(u64),
    Moment(usize),
    Now,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Over,
    GoingOn,
    Ahead,
}

pub(super) fn stage(moment: &Moment, now: u64) -> Stage {
    if now < moment.at {
        Stage::Ahead
    } else if moment.until.is_some_and(|until| now < until) {
        Stage::GoingOn
    } else {
        Stage::Over
    }
}

pub(super) fn lay(moments: &[Moment], now: u64, days: bool, line: bool, zone: &TimeZone) -> Vec<Item> {
    let mut order: Vec<usize> = (0..moments.len()).collect();
    let day = |at: usize| if days { day_number(moments[at].at, zone) } else { 0 };
    order.sort_by_key(|at| (day(*at), !moments[*at].all_day, moments[*at].at));
    let today = day_number(now, zone);
    let mut made = Vec::with_capacity(order.len() + 8);
    let mut last = None;
    let mut open = line;
    for at in order {
        let here = day(at);
        let started = moments[at].all_day || moments[at].at <= now;
        if days && open && here > today {
            open = false;
            if last == Some(today) {
                made.push(Item::Now);
            }
        }
        if days && last != Some(here) {
            made.push(Item::Day(moments[at].at));
            last = Some(here);
        }
        if open && !started && (!days || here == today) {
            made.push(Item::Now);
            open = false;
        }
        made.push(Item::Moment(at));
    }
    if open && !moments.is_empty() && (!days || last == Some(today)) {
        made.push(Item::Now);
    }
    made
}

pub(super) fn wait(moments: &[Moment], now: u64) -> Duration {
    let minute = MINUTE - now % MINUTE;
    let next = moments.iter().flat_map(|moment| [Some(moment.at), moment.until]).flatten().filter(|at| *at > now).map(|at| at - now).min();
    Duration::from_millis(next.map_or(minute, |next| next.min(minute)))
}
