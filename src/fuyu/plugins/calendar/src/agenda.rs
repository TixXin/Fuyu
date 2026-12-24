use fuyu_contracts_planner::calendar::Event;
use fuyu_contracts_planner::todos::Todo;

use crate::civil::{DAY_MS, HOUR_MS, MINUTE_MS, civil_from_days, day_of, days_from_civil, month_len, nth_weekday, parse_date};
use crate::link::{custom_link, https_links};
use crate::model::{Prefs, absolute};

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shown {
    pub event: Event,
    pub calendars: Vec<String>,
    pub todo: bool,
}

#[derive(Clone, Copy)]
pub struct Filter<'a> {
    pub prefs: &'a Prefs,
    pub hidden: &'a [String],
    pub offset: i32,
}

fn normal(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

fn clock(written: &str) -> Option<(i64, &str)> {
    let digits = written.bytes().take_while(u8::is_ascii_digit).count();
    if digits == 0 || digits > 2 {
        return None;
    }
    let rest = &written[digits..];
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?;
    let minutes = rest.get(..2).filter(|m| m.bytes().all(|b| b.is_ascii_digit()))?;
    let (hour, minute): (i64, i64) = (written[..digits].parse().ok()?, minutes.parse().ok()?);
    (hour < 24 && minute < 60).then_some((hour * HOUR_MS + minute * MINUTE_MS, &rest[2..]))
}

pub fn timed_title(title: &str) -> Option<(i64, Option<i64>, &str)> {
    let (start, rest) = clock(title.trim_start())?;
    let trimmed = rest.trim_start();
    let range = trimmed
        .strip_prefix(['-', '~', '～', '–', '—'])
        .and_then(|rest| clock(rest.trim_start()));
    let (end, rest) = match range {
        Some((end, rest)) => (Some(end), rest),
        None => (None, rest),
    };
    let body = rest.strip_prefix(char::is_whitespace)?.trim();
    (!body.is_empty()).then_some((start, end, body))
}

pub fn todo_events(todos: &[Todo], today: i64, offset: i32, calendar: &str) -> Vec<Shown> {
    let midnight = today * DAY_MS - i64::from(offset) * MINUTE_MS;
    todos
        .iter()
        .filter(|todo| !todo.completed)
        .filter_map(|todo| {
            let event = timed_event(&todo.title, todo.time.as_deref(), midnight)?;
            let event = Event { uid: format!("todo:{}", todo.id), calendar: calendar.to_owned(), ..event };
            Some(Shown { calendars: vec![event.calendar.clone()], event, todo: true })
        })
        .collect()
}

pub fn scheduled_events(todos: &[Todo], offset: i32, calendar: &str, timed: bool) -> Vec<Shown> {
    let shift = i64::from(offset) * MINUTE_MS;
    todos
        .iter()
        .filter(|todo| !todo.completed)
        .filter_map(|todo| {
            let day = parse_date(&todo.date)?;
            let midnight = day * DAY_MS - shift;
            let event = timed_event(&todo.title, todo.time.as_deref(), midnight).filter(|_| timed).unwrap_or_else(|| Event {
                title: todo.title.trim().to_owned(),
                start_ms: midnight,
                end_ms: midnight + DAY_MS,
                all_day: true,
                ..Event::default()
            });
            let event = Event { uid: format!("scheduled:{}", todo.id), calendar: calendar.to_owned(), ..event };
            Some(Shown { calendars: vec![event.calendar.clone()], event, todo: true })
        })
        .collect()
}

fn timed_event(written: &str, set: Option<&str>, midnight: i64) -> Option<Event> {
    let written_time = timed_title(written);
    let start = set.and_then(|time| clock(time).map(|(at, _)| at)).or(written_time.map(|(start, ..)| start))?;
    let body = written_time.map_or(written.trim(), |(.., body)| body);
    let end = written_time.and_then(|(from, end, _)| end.filter(|_| from == start)).filter(|end| *end > start);
    let link = https_links(body).next().map(str::to_owned);
    let without = link.as_deref().map(|link| body.replacen(link, "", 1));
    let title = without.map(|title| title.trim().to_owned()).filter(|title| !title.is_empty());
    Some(Event {
        title: title.unwrap_or_else(|| body.to_owned()),
        start_ms: midnight + start,
        end_ms: midnight + end.unwrap_or(start + 30 * MINUTE_MS),
        meeting_link: link,
        ..Event::default()
    })
}

fn all_in(calendars: &[String], listed: &[String]) -> bool {
    !calendars.is_empty() && calendars.iter().all(|name| listed.contains(name))
}

pub fn combine<'a>(events: impl Iterator<Item = &'a Event>, todos: Vec<Shown>, filter: Filter<'_>) -> Vec<Shown> {
    let domain = crate::link::custom_domain(&filter.prefs.domain);
    let mut all: Vec<Shown> = events
        .filter(|event| !(filter.prefs.hide_declined && event.declined))
        .map(|event| {
            let mut event = absolute(event, filter.offset);
            if event.meeting_link.is_none()
                && let (Some(domain), Some(location)) = (&domain, &event.location)
            {
                event.meeting_link = custom_link(domain, &[location]);
            }
            Shown { calendars: vec![event.calendar.clone()], event, todo: false }
        })
        .filter(|shown| !all_in(&shown.calendars, filter.hidden))
        .collect();
    all.extend(todos);
    all.sort_by(|a, b| (a.event.start_ms, &a.event.uid).cmp(&(b.event.start_ms, &b.event.uid)));
    all.dedup_by(|b, a| !a.event.uid.is_empty() && a.event.uid == b.event.uid && a.event.start_ms == b.event.start_ms && a.calendars == b.calendars);
    if filter.prefs.merge { merge(all) } else { all }
}

fn merge(events: Vec<Shown>) -> Vec<Shown> {
    let mut out: Vec<Shown> = Vec::new();
    for incoming in events {
        let title = normal(&incoming.event.title);
        if incoming.todo || title.is_empty() {
            out.push(incoming);
            continue;
        }
        let place = |event: &Event| normal(event.location.as_deref().unwrap_or(""));
        let wanted = place(&incoming.event);
        let same: Vec<usize> = (0..out.len())
            .rev()
            .take_while(|at| out[*at].event.start_ms == incoming.event.start_ms)
            .filter(|at| {
                let kept = &out[*at];
                !kept.todo
                    && kept.event.end_ms == incoming.event.end_ms
                    && kept.event.all_day == incoming.event.all_day
                    && normal(&kept.event.title) == title
            })
            .collect();
        let target = if wanted.is_empty() {
            same.last().copied()
        } else {
            same.iter()
                .rev()
                .find(|at| place(&out[**at].event) == wanted)
                .or_else(|| same.iter().rev().find(|at| place(&out[**at].event).is_empty()))
                .copied()
        };
        let Some(target) = target else {
            out.push(incoming);
            continue;
        };
        let kept = &mut out[target];
        if kept.event.location.as_deref().is_none_or(str::is_empty) {
            kept.event.location = incoming.event.location;
        }
        if kept.event.meeting_link.is_none() {
            kept.event.meeting_link = incoming.event.meeting_link;
        }
        kept.event.declined &= incoming.event.declined;
        kept.event.free &= incoming.event.free;
        for name in incoming.calendars {
            if !kept.calendars.contains(&name) {
                kept.calendars.push(name);
            }
        }
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Off,
    Work,
}

pub fn holiday_title(title: &str) -> Option<(&str, Mark)> {
    let title = title.trim();
    [("（休）", Mark::Off), ("(休)", Mark::Off), ("（班）", Mark::Work), ("(班)", Mark::Work)]
        .iter()
        .find_map(|(suffix, mark)| title.strip_suffix(suffix).map(|name| (name.trim(), *mark)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Special {
    pub name: String,
    pub mark: Mark,
}

pub fn marks(events: &[Shown], offset: i32) -> std::collections::BTreeMap<i64, Special> {
    let mut marks = std::collections::BTreeMap::<i64, Special>::new();
    for shown in events.iter().filter(|shown| shown.event.all_day) {
        let Some((name, mark)) = holiday_title(&shown.event.title) else { continue };
        let first = day_of(shown.event.start_ms + i64::from(offset) * MINUTE_MS);
        let span = ((shown.event.end_ms - shown.event.start_ms + DAY_MS / 2) / DAY_MS).clamp(1, 31);
        for day in first..first + span {
            if mark == Mark::Work || !marks.contains_key(&day) {
                marks.insert(day, Special { name: name.to_owned(), mark });
            }
        }
    }
    marks
}

const WORLD_ZH: &str = "0202 世界湿地日,0314 白色情人节,0315 消费者权益日,0321 世界森林日,0322 世界水日,0323 世界气象日,0407 世界卫生日,0422 世界地球日,0423 世界读书日,0508 世界红十字日,0515 国际家庭日,0518 国际博物馆日,0531 世界无烟日,0605 世界环境日,0608 世界海洋日,0626 国际禁毒日,0711 世界人口日,0812 国际青年日,0921 国际和平日,1004 世界动物日,1016 世界粮食日,1024 联合国日,1031 万圣夜,1101 万圣节,1201 世界艾滋病日,1203 国际残疾人日,1210 世界人权日,1220 澳门回归纪念日";
const WORLD_EN: &str = "0101 New Year's Day,0202 World Wetlands Day,0214 Valentine's Day,0308 International Women's Day,0314 White Day,0315 Consumer Rights Day,0321 Day of Forests,0322 World Water Day,0323 Meteorological Day,0401 April Fools' Day,0407 World Health Day,0422 Earth Day,0423 World Book Day,0501 Labour Day,0508 Red Cross Day,0515 Day of Families,0518 Museum Day,0531 No Tobacco Day,0601 Children's Day,0605 Environment Day,0608 World Oceans Day,0626 Day Against Drug Abuse,0711 Population Day,0812 Youth Day,0921 Day of Peace,1004 World Animal Day,1016 World Food Day,1024 United Nations Day,1031 Halloween,1101 All Saints' Day,1201 World AIDS Day,1203 Day of Persons with Disabilities,1210 Human Rights Day,1220 Macao Day,1224 Christmas Eve,1225 Christmas";

fn easter(year: i32) -> i64 {
    let (a, b, c) = (year % 19, year / 100, year % 100);
    let h = (19 * a + b - b / 4 - (b - (b + 8) / 25 + 1) / 3 + 15) % 30;
    let l = (32 + 2 * (b % 4) + 2 * (c / 4) - h - c % 4) % 7;
    let m = (a + 11 * h + 22 * l) / 451;
    let month = (h + l - 7 * m + 114) / 31;
    let day = (h + l - 7 * m + 114) % 31 + 1;
    days_from_civil(year, month as u32, day as u32)
}

pub fn world_day(day: i64, english: bool) -> Option<&'static str> {
    let (year, month, date) = civil_from_days(day);
    let nth = |wanted: u32, ordinal: i64| {
        nth_weekday(days_from_civil(year, month, 1), i64::from(month_len(year, month)), wanted, ordinal) == Some(day)
    };
    if english {
        if day == easter(year) {
            return Some("Easter Sunday");
        }
        if month == 5 && nth(6, 2) {
            return Some("Mother's Day");
        }
        if month == 6 && nth(6, 3) {
            return Some("Father's Day");
        }
    } else if day == easter(year) {
        return Some("复活节");
    }
    if month == 11 && nth(3, 4) {
        return Some(if english { "Thanksgiving" } else { "感恩节" });
    }
    let table = if english { WORLD_EN } else { WORLD_ZH };
    let key = format!("{month:02}{date:02} ");
    table.split(',').find_map(|entry| entry.strip_prefix(&key))
}
