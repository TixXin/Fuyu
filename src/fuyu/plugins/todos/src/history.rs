use std::collections::BTreeMap;

use fuyu_plugin::view::{Button, Node, Stack, Tone, badge, button, column, empty, icon, markdown, row, row_item, text};
use fuyu_plugin::{Env, Row};

use crate::book::Record;
use crate::item::Todo;
use crate::page::{date_label, listed, priority_badge};
use crate::{Act, DAYS_LIST, REVIEW_LIST, Todos, day, lock};

const TOP_PROJECTS: usize = 3;

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Week {
    pub days: Vec<(String, usize)>,
    pub done: usize,
    pub minutes: u64,
    pub projects: Vec<(Option<String>, u64)>,
}

pub fn week(past: &BTreeMap<String, Record>, live: &[Todo], today: &str, first: u8) -> Week {
    let back = (i32::from(day::weekday(today)) - i32::from(first)).rem_euclid(7);
    let start = day::add(today, -back);
    let mut week = Week::default();
    let mut projects: BTreeMap<Option<String>, u64> = BTreeMap::new();
    for offset in 0..7 {
        let date = day::add(&start, offset);
        let todos: &[Todo] =
            if date == today { live } else { past.get(&date).filter(|_| date.as_str() < today).map_or(&[], |record| record.as_slice()) };
        let done = todos.iter().filter(|todo| todo.completed).count();
        week.done += done;
        week.days.push((date, done));
        for todo in todos.iter().filter(|todo| todo.focus_minutes > 0) {
            *projects.entry(todo.project.clone()).or_default() += u64::from(todo.focus_minutes);
        }
    }
    week.minutes = projects.values().sum();
    week.projects = projects.into_iter().collect();
    week.projects.sort_by_key(|project| std::cmp::Reverse(project.1));
    week.projects.truncate(TOP_PROJECTS);
    week
}

fn minutes(env: &Env, total: u64) -> String {
    if total < 60 {
        env.tf("time.minutes", &[("m", &total)])
    } else {
        env.tf("time.hours", &[("h", &(total / 60)), ("m", &(total % 60))])
    }
}

fn summary(env: &Env, week: &Week) -> Stack {
    let days = week.days.iter().map(|(date, done)| {
        let name = crate::page::weekday_name(env, date);
        Node::from(column([Node::from(text(name).dim()), text(done.to_string()).bold().into()]))
    });
    let mut block = column([Node::from(text(env.tf("week.done", &[("n", &week.done)]))), row(days).wrap().into()]);
    if week.minutes > 0 {
        block = block.push(text(env.tf("week.focus", &[("time", &minutes(env, week.minutes))])));
        for (project, total) in &week.projects {
            let name = project.clone().unwrap_or_else(|| env.t("filter.inbox").to_owned());
            block = block.push(text(format!("{name} · {}", minutes(env, *total))).dim());
        }
    }
    block.title(env.t("week.title")).foldable("week", true)
}

fn recorded(todos: &Todos) -> Vec<(String, usize, usize)> {
    let core = lock(&todos.core);
    core.book
        .past
        .range(..core.book.today.clone())
        .rev()
        .map(|(date, record)| (date.clone(), record.iter().filter(|todo| todo.completed).count(), record.len()))
        .collect()
}

pub(crate) fn day_rows(todos: &Todos, env: &Env) -> Vec<Row> {
    recorded(todos)
        .into_iter()
        .map(|(date, done, total)| {
            row_item(date.as_str(), date_label(env, &date))
                .meta(text(env.tf("today.progress", &[("done", &done), ("total", &total)])).dim())
                .on(Act::Review(date.clone()))
        })
        .collect()
}

pub(crate) fn view(todos: &Todos, env: &Env, mut page: Stack) -> Stack {
    if env.setting("showWeekSummary") {
        let first = if env.locale().starts_with("zh") { 1 } else { 7 };
        let week = {
            let core = lock(&todos.core);
            week(&core.book.past, &core.book.live, &core.book.today, first)
        };
        page = page.push(summary(env, &week));
    }
    let days = day_rows(todos, env);
    let has_days = !days.is_empty();
    page = page.push(listed(DAYS_LIST, || days).empty(empty(env.t("history.empty"))));
    if has_days {
        page = page.push(
            button(env.t("history.clear"))
                .danger()
                .confirm(env.t("history.clear_confirm"))
                .on(Act::ClearHistory),
        );
    }
    page
}

pub(crate) fn review_rows(todos: &Todos, env: &Env) -> Vec<Row> {
    let Some(date) = todos.screen.review.as_deref() else {
        return Vec::new();
    };
    let record = lock(&todos.core).book.past.get(date).cloned().unwrap_or_default();
    record
        .iter()
        .map(|todo| {
            let (mark, key) = if todo.completed { ("circle-check", "history.done") } else { ("circle", "history.open") };
            let mut line = row_item(todo.id.as_str(), todo.title.as_str()).lead(icon(mark).name(env.t(key)));
            if let Some(priority) = &todo.priority {
                line = line.meta(priority_badge(env, priority));
            }
            if let Some(project) = &todo.project {
                line = line.meta(badge(project.as_str()));
            }
            if todo.focus_minutes > 0 {
                line = line.meta(text(env.tf("row.focus", &[("n", &todo.focus_minutes)])).tone(Tone::Dim));
            }
            if !todo.note.is_empty() {
                line = line.extra(text(todo.note.as_str()).dim());
            }
            line
        })
        .collect()
}

pub(crate) fn review(todos: &Todos, env: &Env, date: &str) -> Stack {
    let header = row([
        Node::from(Button::icon_only("arrow-left", env.t("back")).on(Act::Back)),
        text(date_label(env, date)).bold().grow().into(),
    ]);
    let mut page = column([
        Node::from(header),
        listed(REVIEW_LIST, || review_rows(todos, env)).empty(empty(env.t("history.no_record"))).into(),
    ]);
    let note = todos.screen.review_note.as_ref().filter(|(day, note)| day == date && !note.trim().is_empty());
    if let Some((_, note)) = note {
        page = page.push(column([Node::from(markdown(note.as_str()))]).title(env.t("history.note")));
    }
    page
}
