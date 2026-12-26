use fuyu_contracts_planner::todos::Priority;

use crate::day;
use crate::item::{Repeat, RepeatKind, clean_project};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Typed {
    pub title: String,
    pub project: Option<String>,
    pub priority: Option<Priority>,
    pub date: Option<String>,
    pub repeat: Option<Repeat>,
}

fn priority(token: &str) -> Option<Priority> {
    match token.to_ascii_lowercase().as_str() {
        "!1" | "！1" | "p1" => Some(Priority::High),
        "!2" | "！2" | "p2" => Some(Priority::Medium),
        "!3" | "！3" | "p3" => Some(Priority::Low),
        _ => None,
    }
}

fn marked(token: &str) -> Option<&str> {
    token.strip_prefix('@').or_else(|| token.strip_prefix('＠')).filter(|body| !body.is_empty())
}

fn repeat(token: &str) -> Option<Repeat> {
    let kind = match marked(token)?.to_ascii_lowercase().as_str() {
        "每天" | "每日" | "daily" => RepeatKind::Daily,
        "工作日" | "法定工作日" | "workday" | "workdays" => RepeatKind::Workdays,
        "每周" | "weekly" => RepeatKind::Weekly,
        "每月" | "monthly" => RepeatKind::Monthly,
        "每年" | "yearly" => RepeatKind::Yearly,
        "农历每年" | "每年农历" => RepeatKind::LunarYearly,
        _ => return None,
    };
    Some(Repeat::of(kind))
}

fn month_day(body: &str, today: &str) -> Option<String> {
    let (month, day) = body.split_once('-')?;
    let short = |part: &str| (1..=2).contains(&part.len()) && part.bytes().all(|byte| byte.is_ascii_digit());
    if !short(month) || !short(day) {
        return None;
    }
    let (month, number): (u32, u32) = (month.parse().ok()?, day.parse().ok()?);
    let year = day::parts(today)?.0;
    let shaped = |year: i32| {
        let date = format!("{year:04}-{month:02}-{number:02}");
        day::valid(&date).then_some(date)
    };
    let current = shaped(year);
    match &current {
        Some(date) if date.as_str() >= today => current,
        _ => shaped(year + 1).or(current),
    }
}

fn date(token: &str, today: &str) -> Option<String> {
    let body = marked(token)?;
    match body.to_ascii_lowercase().as_str() {
        "今天" | "today" => return Some(today.to_owned()),
        "明天" | "tomorrow" => return Some(day::add(today, 1)),
        "后天" => return Some(day::add(today, 2)),
        _ => {}
    }
    if let Some(name) = body.strip_prefix("下周") {
        let offset = match name {
            "一" => 0,
            "二" => 1,
            "三" => 2,
            "四" => 3,
            "五" => 4,
            "六" => 5,
            "日" | "天" => 6,
            _ => return None,
        };
        let monday = day::add(today, 8 - i32::from(day::weekday(today)));
        return Some(day::add(&monday, offset));
    }
    if day::valid(body) {
        return Some(body.to_owned());
    }
    month_day(body, today)
}

fn project(token: &str) -> Option<String> {
    let name = token.strip_prefix('#').or_else(|| token.strip_prefix('＃'))?;
    if name.is_empty() || name.contains('#') || name.chars().all(|character| character.is_ascii_digit()) {
        return None;
    }
    clean_project(name)
}

pub fn parse(input: &str, today: &str, enabled: bool) -> Typed {
    let trimmed = input.trim();
    let whole = || Typed { title: trimmed.to_owned(), ..Typed::default() };
    let tokens: Vec<&str> = trimmed.split_whitespace().collect();
    if !enabled || tokens.len() <= 1 {
        return whole();
    }
    let is_meta = |token: &str| priority(token).is_some() || repeat(token).is_some() || date(token, today).is_some();
    let mut typed = Typed::default();
    let mut kept = Vec::new();
    for (at, token) in tokens.iter().enumerate() {
        if typed.project.is_none()
            && (kept.is_empty() || tokens[at + 1..].iter().all(|later| is_meta(later)))
            && let Some(found) = project(token)
        {
            typed.project = Some(found);
            continue;
        }
        if typed.priority.is_none()
            && let Some(found) = priority(token)
        {
            typed.priority = Some(found);
            continue;
        }
        if typed.repeat.is_none()
            && let Some(found) = repeat(token)
        {
            typed.repeat = Some(found);
            continue;
        }
        if typed.date.is_none()
            && let Some(found) = date(token, today)
        {
            typed.date = Some(found);
            continue;
        }
        kept.push(*token);
    }
    if kept.is_empty() {
        return whole();
    }
    typed.title = kept.join(" ");
    typed
}

fn hour_minute(text: &str) -> Option<(u32, u32, &str)> {
    let hours = text.bytes().take_while(u8::is_ascii_digit).count();
    if !(1..=2).contains(&hours) {
        return None;
    }
    let rest = &text[hours..];
    let rest = rest.strip_prefix(':').or_else(|| rest.strip_prefix('：'))?;
    let minutes = rest.bytes().take_while(u8::is_ascii_digit).count();
    if minutes != 2 {
        return None;
    }
    let (hour, minute) = (text[..hours].parse().ok()?, rest[..2].parse().ok()?);
    (hour < 24 && minute < 60).then(|| (hour, minute, &rest[2..]))
}

pub fn leading_time(title: &str) -> Option<(u32, u32, &str)> {
    let (hour, minute, mut rest) = hour_minute(title.trim_start())?;
    if let Some(after) = rest.trim_start().strip_prefix(['-', '~', '～', '–', '—']) {
        rest = hour_minute(after.trim_start())?.2;
    }
    let label = rest.trim_start();
    (label.len() < rest.len() && !label.is_empty()).then_some((hour, minute, label))
}
