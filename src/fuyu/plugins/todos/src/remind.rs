use std::collections::BTreeMap;

use fuyu_plugin::Env;
use fuyu_system_base::timer::{Action, Notice};
use serde::{Deserialize, Serialize};

use crate::book::Book;
use crate::day;
use crate::settings::{Level, Rules};

pub const DAY: &str = "day";
pub const DONE: &str = "done";

const MINUTE: i64 = 60_000;
const WINDOW: i64 = 5 * MINUTE;
const WRAP_WINDOW: i64 = 30 * MINUTE;
const SCHEDULED_DAYS: i32 = 30;
const MOST: usize = 200;
const UNSET: i64 = i64::MIN;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Armed {
    pub at: i64,
    pub notice: String,
    pub rung: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Wanted {
    pub id: String,
    pub at: i64,
    pub notice: Option<Notice>,
    pub anytime: bool,
}

pub fn todo_of(timer: &str) -> Option<&str> {
    let rest = timer.strip_prefix("timed:").or_else(|| timer.strip_prefix("deadline:"))?;
    rest.rsplit_once('#').map(|(id, _)| id)
}

pub fn fingerprint(notice: Option<&Notice>) -> String {
    notice.map_or_else(String::new, |notice| format!("{}\n{}", notice.title, notice.body))
}

fn notice(env: &Env, title: String, body: String, completable: bool, expires: Option<i64>) -> Notice {
    let actions = if completable { vec![Action { id: DONE.into(), label: env.t("notice.done").into() }] } else { Vec::new() };
    Notice {
        title,
        body,
        actions,
        snooze: true,
        expires_after_ms: expires.and_then(|expires| u64::try_from(expires).ok()),
        ..Notice::default()
    }
}

fn timed(book: &Book, rules: &Rules, env: &Env, now: i64, offset: i32, wanted: &mut Vec<Wanted>) {
    if !rules.timed {
        return;
    }
    for todo in book.live.iter().filter(|todo| !todo.completed) {
        let Some(scheduled) =
            todo.due_time().and_then(|(hour, minute)| day::instant(&book.today, hour, minute, rules.day_start, offset))
        else {
            continue;
        };
        let ahead = rules.approaching_minutes * MINUTE;
        let late = rules.overdue_minutes * MINUTE;
        let due_window = if rules.overdue_level == Level::Strong { late.min(WINDOW) } else { WINDOW };
        let stages = [
            ("approaching", rules.approaching_level, scheduled - ahead, ahead),
            ("due", rules.due_level, scheduled, due_window),
            ("overdue", rules.overdue_level, scheduled + late, WINDOW),
        ];
        for (stage, level, at, window) in stages {
            if level != Level::Strong || at + window <= now {
                continue;
            }
            let body = match stage {
                "approaching" => env.tf("notice.ahead", &[("n", &rules.approaching_minutes)]),
                "due" => env.t("notice.due").to_owned(),
                _ => env.tf("notice.overdue", &[("n", &rules.overdue_minutes)]),
            };
            wanted.push(Wanted {
                id: format!("timed:{}#{stage}", todo.id),
                at,
                notice: Some(notice(env, todo.title.clone(), body, true, Some(window))),
                anytime: false,
            });
        }
    }
}

pub fn deadline_stage(left: i32, rules: &Rules) -> Option<(&'static str, Level)> {
    if left == 0 {
        Some(("due", rules.due_level))
    } else if left > 0 && left <= rules.approaching_days {
        Some(("approaching", rules.approaching_level))
    } else if left <= -rules.overdue_days {
        Some(("overdue", rules.overdue_level))
    } else {
        None
    }
}

fn deadlines(book: &Book, rules: &Rules, env: &Env, now: i64, offset: i32, wanted: &mut Vec<Wanted>) {
    if !rules.deadline {
        return;
    }
    let Some(start) = day::boundary(&book.today, rules.day_start, offset) else {
        return;
    };
    for todo in book.live.iter().filter(|todo| !todo.completed) {
        let Some(deadline) = todo.deadline.as_deref().filter(|date| day::valid(date)) else {
            continue;
        };
        let left = day::between(&book.today, deadline);
        let Some((stage, Level::Strong)) = deadline_stage(left, rules) else {
            continue;
        };
        let title = match stage {
            "due" => env.t("notice.deadline_today").to_owned(),
            "approaching" if left == 1 => env.t("notice.deadline_tomorrow").to_owned(),
            "approaching" => env.tf("notice.deadline_in", &[("n", &left)]),
            _ => env.tf("notice.deadline_past", &[("n", &-left)]),
        };
        wanted.push(Wanted {
            id: format!("deadline:{}#{stage}.{}", todo.id, book.today),
            at: start.max(now),
            notice: Some(notice(env, title, todo.title.clone(), true, None)),
            anytime: true,
        });
    }
}

fn scheduled(book: &Book, rules: &Rules, env: &Env, now: i64, offset: i32, wanted: &mut Vec<Wanted>) {
    let until = day::add(&book.today, SCHEDULED_DAYS);
    for todo in &book.later {
        let Some(date) = todo.planned.as_deref().filter(|date| *date <= until.as_str()) else {
            continue;
        };
        if !rules.due_scope.takes(todo.priority) {
            continue;
        }
        let Some(at) = day::boundary(date, rules.day_start, offset).filter(|at| *at > now) else {
            continue;
        };
        let key = if rules.due_scope == crate::settings::DueScope::High { "notice.scheduled_high" } else { "notice.scheduled" };
        wanted.push(Wanted {
            id: format!("scheduled:{}#{date}", todo.id),
            at,
            notice: Some(notice(env, env.t(key).to_owned(), todo.title.clone(), false, None)),
            anytime: false,
        });
    }
}

fn wrap_up(book: &Book, rules: &Rules, env: &Env, now: i64, offset: i32, wanted: &mut Vec<Wanted>) {
    let open = book.open_count();
    let Some((hour, minute)) = rules.wrap_up.filter(|_| open > 0) else {
        return;
    };
    let Some(at) = day::instant(&book.today, hour, minute, rules.day_start, offset).filter(|at| at + WRAP_WINDOW > now) else {
        return;
    };
    let body = if open == 1 { env.t("notice.wrap_one").to_owned() } else { env.tf("notice.wrap", &[("n", &open)]) };
    wanted.push(Wanted {
        id: format!("wrap:{}", book.today),
        at,
        notice: Some(notice(env, env.t("notice.wrap_title").to_owned(), body, false, Some(WRAP_WINDOW))),
        anytime: false,
    });
}

pub fn wanted(book: &Book, rules: &Rules, env: &Env, now: i64, offset: i32) -> Vec<Wanted> {
    let mut wanted = Vec::new();
    if let Some(at) = day::boundary(&day::add(&book.today, 1), rules.day_start, offset) {
        wanted.push(Wanted { id: DAY.into(), at, notice: None, anytime: false });
    }
    timed(book, rules, env, now, offset, &mut wanted);
    deadlines(book, rules, env, now, offset, &mut wanted);
    wrap_up(book, rules, env, now, offset, &mut wanted);
    scheduled(book, rules, env, now, offset, &mut wanted);
    wanted.sort_by_key(|one| (one.id != DAY, one.at));
    wanted.truncate(MOST);
    wanted
}

pub struct Plan {
    pub set: Vec<Wanted>,
    pub cancel: Vec<String>,
}

pub fn forget(armed: &mut BTreeMap<String, Armed>) {
    for one in armed.values_mut().filter(|one| !one.rung) {
        one.at = UNSET;
    }
}

pub fn plan(armed: &mut BTreeMap<String, Armed>, wanted: Vec<Wanted>) -> Plan {
    let cancel: Vec<String> = armed.keys().filter(|id| wanted.iter().all(|one| &one.id != *id)).cloned().collect();
    for id in &cancel {
        armed.remove(id);
    }
    let mut set = Vec::new();
    for mut one in wanted {
        let notice = fingerprint(one.notice.as_ref());
        if let Some(there) = armed.get_mut(&one.id) {
            if one.anytime && there.at != UNSET {
                one.at = there.at;
            }
            if there.at == one.at && (there.notice == notice || there.rung) {
                there.notice = notice;
                continue;
            }
        }
        armed.insert(one.id.clone(), Armed { at: one.at, notice, rung: false });
        set.push(one);
    }
    Plan { set, cancel }
}
