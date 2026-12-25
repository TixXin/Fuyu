use fuyu_plugin::Env;

use crate::day;
use crate::lunar;
use crate::model::{Calendar, CountdownItem, Kind, Reading, RepeatRule, effective_date, read_item, resolve_lunar_ref};

const EN_DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const ZH_DAYS: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

pub fn is_zh(env: &Env) -> bool {
    env.locale().starts_with("zh")
}

pub fn ordinal(day: u32) -> String {
    if (11..=13).contains(&day) {
        return format!("{day}th");
    }
    let suffix = match day % 10 {
        1 => "st",
        2 => "nd",
        3 => "rd",
        _ => "th",
    };
    format!("{day}{suffix}")
}

pub fn repeat_label(item: &CountdownItem, env: &Env) -> String {
    match &item.repeat_rule {
        None if item.repeat => env.t("repeat.year").to_owned(),
        None => String::new(),
        Some(RepeatRule::Month) => {
            let day_num = day::parts(&item.date).map_or(1, |(_, _, d)| d);
            if is_zh(env) {
                env.tf("repeat.monthlyShort", &[("d", &day_num)])
            } else {
                let ord = ordinal(day_num);
                env.tf("repeat.monthlyShort", &[("d", &ord)])
            }
        }
        Some(RepeatRule::Week { weekdays }) => {
            if weekdays.len() == 7 {
                return env.t("repeat.everyDay").to_owned();
            }
            let zh = is_zh(env);
            let names: Vec<&str> = weekdays
                .iter()
                .filter_map(|&d| (if zh { ZH_DAYS } else { EN_DAYS }).get(d as usize).copied())
                .collect();
            let joined = names.join(if zh { "、" } else { ", " });
            env.tf("repeat.weeklyPrefix", &[("days", &joined)])
        }
    }
}

pub fn format_item_date(item: &CountdownItem, today: &str, env: &Env, include_solar: bool) -> String {
    if item.repeat_rule.is_some() && item.kind != Kind::Anniversary {
        return effective_date(item, today);
    }
    if item.calendar != Calendar::Lunar {
        return item.date.clone();
    }
    let Some(lunar_ref) = resolve_lunar_ref(item) else {
        return item.date.clone();
    };
    let lunar_label = lunar::format_date(lunar_ref, is_zh(env), !item.repeat);
    if !include_solar {
        return lunar_label;
    }
    let solar = if item.repeat { effective_date(item, today) } else { item.date.clone() };
    format!("{lunar_label} ({solar})")
}

pub fn row_label(reading: Reading, env: &Env) -> String {
    match reading {
        Reading::Today => env.t("reading.today").to_owned(),
        Reading::Left(1) => env.t("reading.daysLeftOne").to_owned(),
        Reading::Left(days) => env.tf("reading.daysLeft", &[("n", &days)]),
        Reading::Past(1) => env.t("reading.daysPastOne").to_owned(),
        Reading::Past(days) => env.tf("reading.daysPast", &[("n", &days)]),
        Reading::Day(n) => env.tf("reading.dayN", &[("n", &n)]),
    }
}

pub fn hero_label(reading: Reading, env: &Env) -> String {
    match reading {
        Reading::Left(1) => env.t("reading.heroDaysOne").to_owned(),
        Reading::Left(days) => env.tf("reading.heroDays", &[("n", &days)]),
        other => row_label(other, env),
    }
}

pub fn bar_label(reading: Reading, env: &Env) -> String {
    match reading {
        Reading::Today => env.t("reading.today").to_owned(),
        Reading::Left(days) => env.tf("reading.barLeft", &[("n", &days)]),
        Reading::Past(days) => env.tf("reading.barPast", &[("n", &days)]),
        Reading::Day(n) => env.tf("reading.barDayN", &[("n", &n)]),
    }
}

pub fn describe_item(item: &CountdownItem, today: &str, env: &Env) -> String {
    let mut parts = vec![format_item_date(item, today, env, true)];
    if item.kind == Kind::Anniversary {
        parts.push(env.t("manage.kindAnniversary").to_owned());
    }
    let rep = repeat_label(item, env);
    if !rep.is_empty() {
        parts.push(rep);
    }
    parts.push(row_label(read_item(item, today), env));
    parts.join(" · ")
}

pub fn remind_today(title: &str, years: i32, env: &Env) -> (String, String) {
    let head = match years {
        ..=0 => env.tf("remind.todayTitle", &[("title", &title)]),
        1 => env.tf("remind.todayYearOne", &[("title", &title)]),
        n => env.tf("remind.todayYears", &[("title", &title), ("n", &n)]),
    };
    (head, env.t("remind.todayBody").to_owned())
}

pub fn remind_ahead(title: &str, days: i32, date: &str, env: &Env) -> (String, String) {
    let head = if days == 1 {
        env.tf("remind.aheadTitleOne", &[("title", &title)])
    } else {
        env.tf("remind.aheadTitle", &[("title", &title), ("n", &days)])
    };
    let body = env.tf("remind.aheadBody", &[("date", &date)]);
    (head, body)
}
