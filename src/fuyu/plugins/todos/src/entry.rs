use fuyu_plugin::{Cx, Point};
use serde_json::Value;

use crate::book::New;
use crate::item::{self, Repeat, RepeatKind, clean_note, clean_project, clean_title, priority_from};
use crate::{Act, Todos, day, lock, now, syntax};

fn field_text(value: Option<Value>) -> String {
    match value {
        Some(Value::String(text)) => text,
        Some(Value::Number(number)) => number.to_string(),
        _ => String::new(),
    }
}

fn field_number(value: Option<Value>) -> u32 {
    value.and_then(|value| value.as_f64()).map_or(0, |number| number.clamp(0.0, 10_000.0) as u32)
}

impl Todos {
    pub(crate) fn add(&mut self, cx: &mut Cx<Act>) {
        let text: String = cx.value().unwrap_or_default();
        let is_page = cx.surface().is_none_or(|surface| surface.point != Point::Widget);
        let filter = self.screen.filter.clone().filter(|_| is_page);
        let draft = self.screen.draft_date.clone().filter(|_| is_page);
        let at = now(cx);
        let mut guard = lock(&self.core);
        let core = &mut *guard;
        let typed = syntax::parse(&text, &core.book.today, core.rules.inline_syntax);
        let filtered = filter.clone().filter(|name| !name.is_empty());
        let project = typed.project.or(filtered).or_else(|| match filter {
            Some(_) => None,
            None => core.rules.default_project.clone().filter(|name| core.book.projects.contains(name)),
        });
        let new = New {
            title: typed.title,
            project,
            priority: typed.priority.or_else(|| core.rules.default_priority.clone()),
            date: typed.date.or(draft),
            repeat: typed.repeat,
            ..New::default()
        };
        let added = core.book.add(new, &core.rules, &core.marks, at).is_some();
        drop(guard);
        if added {
            if is_page {
                self.screen.draft_date = None;
            }
            if let Some(surface) = cx.surface().cloned() {
                cx.edit(&surface, "new", fuyu_plugin::api::Edit::Clear);
            }
        }
    }

    pub(crate) fn field(&mut self, id: &str, cx: &mut Cx<Act>) {
        let Some(key) = cx.row().map(str::to_owned) else {
            return;
        };
        let value: Option<Value> = cx.value();
        let at = now(cx);
        let mut guard = lock(&self.core);
        let core = &mut *guard;
        let Some(todo) = core.book.find(id).cloned() else {
            return;
        };
        let repeat = todo.repeat.clone();
        match key.as_str() {
            "done" => {
                let done = value.and_then(|value| value.as_bool()).unwrap_or(false);
                core.book.set_completed(id, done, &core.marks, at);
            }
            "date" => {
                core.book.reschedule(id, &field_text(value));
            }
            "project" => {
                let name = clean_project(&field_text(value)).and_then(|name| core.book.keep_project(&name));
                if let Some(todo) = core.book.find_mut(id) {
                    todo.project = name;
                }
            }
            "repeat" => {
                let picked = field_text(value);
                let kind = RepeatKind::ALL.into_iter().find(|kind| kind.id() == picked);
                let next = kind.map(|kind| Repeat { kind, ..repeat.unwrap_or_default() });
                core.book.set_repeat(id, next, &core.marks);
            }
            "interval" | "remaining" | "weekdays" | "monthDay" | "month" => {
                if let Some(mut next) = repeat {
                    let number = |value| Some(field_number(value)).filter(|number| *number > 0);
                    match key.as_str() {
                        "interval" => next.interval = number(value),
                        "remaining" => next.remaining = number(value),
                        "monthDay" => next.month_day = number(value),
                        "month" => next.month = number(value),
                        _ => next.weekdays = value.and_then(|value| serde_json::from_value(value).ok()).unwrap_or_default(),
                    }
                    core.book.set_repeat(id, Some(next), &core.marks);
                }
            }
            _ => {
                let text = field_text(value);
                if let Some(todo) = core.book.find_mut(id) {
                    match key.as_str() {
                        "title" => {
                            if let Some(title) = clean_title(&text) {
                                todo.title = title;
                            }
                        }
                        "note" => todo.note = clean_note(&text),
                        "priority" => todo.priority = priority_from(&text),
                        "color" => todo.color = item::Color::ALL.into_iter().find(|color| color.id() == text),
                        "time" => todo.set_time(&text),
                        "deadline" => todo.deadline = Some(text).filter(|date| day::valid(date)),
                        _ => {}
                    }
                }
            }
        }
    }
}
