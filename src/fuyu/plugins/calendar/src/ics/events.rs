use std::collections::{HashMap, HashSet};

use fuyu_contracts_planner::calendar::Event;

use super::property::{Stamp, Written, moment};
use super::{Kept, Reading};
use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, day_of};
use crate::recur::Rule;
use crate::zone::{Zone, built_in};

const MAX_OCCURRENCES: usize = 500;

fn zone_of(written: &Written, zones: &HashMap<String, Zone>, device: i32) -> Zone {
    match written {
        Written::Utc => Zone::Fixed(0),
        Written::Floating => Zone::Fixed(device),
        Written::Named(name) => zones.get(name).cloned().or_else(|| built_in(name)).unwrap_or_else(|| {
            let mut parts = name.rsplit('/');
            let tail = parts.next().zip(parts.next()).map(|(last, area)| format!("{area}/{last}"));
            tail.and_then(|tail| built_in(&tail)).unwrap_or(Zone::Fixed(device))
        }),
    }
}

fn instant(stamp: &Stamp, zones: &HashMap<String, Zone>, device: i32) -> i64 {
    if stamp.date { stamp.wall } else { zone_of(&stamp.zone, zones, device).to_utc(stamp.wall) }
}

enum Until {
    Always,
    Day(i64),
    Instant(i64),
    FirstOnly,
}

fn until(rule: &str, all_day: bool, zone: &Zone, device: i32) -> Until {
    let written = rule.split(';').find_map(|part| {
        let (key, value) = part.split_once('=')?;
        key.trim().eq_ignore_ascii_case("UNTIL").then_some(value)
    });
    let Some(written) = written else { return Until::Always };
    let Some((at, utc, date)) = moment(written) else { return Until::FirstOnly };
    if date {
        return Until::Day(day_of(at));
    }
    match (all_day, utc) {
        (true, true) => {
            let local = at + i64::from(device) * MINUTE_MS;
            let rest = local.rem_euclid(DAY_MS);
            let ends_a_day = rest == 0 || rest == DAY_MS - 1_000 || rest == 23 * HOUR_MS + 59 * MINUTE_MS + 59_000;
            Until::Day(day_of(if ends_a_day { local } else { at }))
        }
        (true, false) => Until::Day(day_of(at)),
        (false, true) => Until::Instant(at),
        (false, false) => Until::Instant(zone.to_utc(at)),
    }
}

pub(super) fn unfold(kept: Vec<Kept>, zones: &HashMap<String, Zone>, reading: &Reading) -> Vec<Event> {
    let device = reading.offset;
    let moved: HashMap<&str, HashSet<i64>> = kept.iter().filter_map(|event| {
        event.replaces.as_ref().map(|at| (event.uid.as_str(), instant(at, zones, device)))
    }).fold(HashMap::new(), |mut all, (uid, at)| {
        all.entry(uid).or_default().insert(at);
        all
    });
    let mut out = Vec::new();
    for event in &kept {
        if event.cancelled {
            continue;
        }
        let all_day = event.start.date;
        let zone = if all_day { Zone::Fixed(0) } else { zone_of(&event.start.zone, zones, device) };
        let start = if all_day { event.start.wall } else { zone.to_utc(event.start.wall) };
        let length = event
            .end
            .as_ref()
            .map(|end| instant(end, zones, device) - start)
            .or(event.duration)
            .filter(|length| *length >= 0 && !(all_day && *length == 0))
            .unwrap_or(if all_day { DAY_MS } else { 0 });
        let shift = if all_day { i64::from(device) * MINUTE_MS } else { 0 };
        let window = (reading.window.from, reading.window.to);
        let mut give = |at: i64| {
            let (from, to) = (at - shift, at + length - shift);
            if to.max(from + 1) > window.0 && from < window.1 {
                out.push(Event::new()
                    .with_uid(event.uid.clone())
                    .with_title(event.title.clone())
                    .with_start_ms(at)
                    .with_end_ms(at + length)
                    .with_all_day(all_day)
                    .with_location(event.location.clone())
                    .with_meeting_link(event.link.clone())
                    .with_calendar(String::new())
                    .with_declined(event.declined)
                    .with_free(event.free));
            }
        };
        let rule = event.rule.as_deref().filter(|_| event.replaces.is_none());
        let Some(rule) = rule else {
            give(start);
            continue;
        };
        let Some(parsed) = Rule::parse(rule) else {
            give(start);
            continue;
        };
        let ends = until(rule, all_day, &zone, device);
        let local = |utc: i64| if all_day { utc } else { zone.to_local(utc) };
        let from = local(window.0 - length) - 2 * DAY_MS;
        let to = local(window.1) + 2 * DAY_MS;
        let walls = parsed.expand(event.start.wall, from, to, MAX_OCCURRENCES, |wall| {
            wall == event.start.wall
                || match ends {
                    Until::Always => true,
                    Until::Day(day) => day_of(wall) <= day,
                    Until::Instant(at) => zone.to_utc(wall) <= at,
                    Until::FirstOnly => false,
                }
        });
        let except: HashSet<i64> = event.except.iter().map(|at| instant(at, zones, device)).collect();
        let replaced = moved.get(event.uid.as_str());
        for wall in walls {
            let at = if all_day { wall } else { zone.to_utc(wall) };
            if !except.contains(&at) && !replaced.is_some_and(|replaced| replaced.contains(&at)) {
                give(at);
            }
        }
    }
    out.sort_by(|a, b| (a.start_ms, &a.title).cmp(&(b.start_ms, &b.title)));
    out
}
