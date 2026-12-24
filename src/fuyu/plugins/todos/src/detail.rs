use fuyu_plugin::view::{
    Button, Control, Field, Node, Opt, Section, Stack, button, column, form, input, list, row, row_item, text,
};
use fuyu_plugin::{Env, Row};

use crate::item::{Color, PRIORITIES, RepeatKind, Todo, priority_id};
use crate::{Act, SUBTASK_LIST, page};

fn options(env: &Env, none: &str, items: impl IntoIterator<Item = (&'static str, String)>) -> Vec<Opt> {
    [Opt::new("none", env.t(none))].into_iter().chain(items.into_iter().map(|(id, key)| Opt::new(id, env.t(&key)))).collect()
}

fn number(value: Option<u32>, most: u32) -> Control {
    Control::Number { value: f64::from(value.unwrap_or(0)), min: 0.0, max: f64::from(most), step: 1.0 }
}

fn main_fields(env: &Env, todo: &Todo, scheduled: bool, today: &str) -> Vec<Field> {
    let priorities = PRIORITIES.map(|priority| (priority_id(priority), format!("priority.{}", priority_id(priority))));
    let colors = Color::ALL.map(|color| (color.id(), format!("color.{}", color.id())));
    let date = todo.planned.clone().filter(|_| scheduled).unwrap_or_else(|| today.to_owned());
    let mut fields =
        vec![Field::new("title", env.t("field.title"), Control::Text { value: todo.title.clone(), placeholder: String::new() })];
    if !scheduled {
        fields.push(Field::new("done", env.t("field.done"), Control::Toggle(todo.completed)));
    }
    fields.extend([
        Field::new(
            "project",
            env.t("field.project"),
            Control::Text {
                value: todo.project.clone().unwrap_or_default(),
                placeholder: env.t("project.placeholder").to_owned(),
            },
        ),
        Field::new(
            "priority",
            env.t("field.priority"),
            Control::Select {
                options: options(env, "priority.none", priorities),
                value: todo.priority.map_or("none", priority_id).to_owned(),
            },
        ),
        Field::new(
            "color",
            env.t("field.color"),
            Control::Select {
                options: options(env, "color.none", colors),
                value: todo.color.map_or("none", Color::id).to_owned(),
            },
        ),
        Field::new("date", env.t("field.date"), Control::Date { value: date }),
        Field::new("time", env.t("field.time"), Control::Time { value: todo.time_key().unwrap_or_default() }),
        Field::new("deadline", env.t("field.deadline"), Control::Date { value: todo.deadline.clone().unwrap_or_default() }),
        Field::new("note", env.t("field.note"), Control::Long { value: todo.note.clone(), placeholder: String::new(), lines: 4 }),
    ]);
    fields
}

fn repeat_fields(env: &Env, todo: &Todo) -> Vec<Field> {
    let current = todo.repeat.as_ref();
    let kinds = RepeatKind::ALL
        .into_iter()
        .filter(|kind| *kind != RepeatKind::LunarYearly || current.is_some_and(|repeat| repeat.kind == *kind))
        .map(|kind| (kind.id(), format!("repeat.{}", kind.id())));
    let value = current.map_or("none", |repeat| repeat.kind.id()).to_owned();
    let mut fields =
        vec![Field::new("repeat", env.t("field.repeat"), Control::Select { options: options(env, "repeat.none", kinds), value })];
    let Some(repeat) = current else {
        return fields;
    };
    fields.push(Field::new("interval", env.t("field.interval"), number(Some(repeat.every()), 365)));
    let mut remaining = Field::new("remaining", env.t("field.remaining"), number(repeat.remaining, 999));
    remaining.help = env.t("field.remaining_help").to_owned();
    fields.push(remaining);
    if repeat.kind == RepeatKind::Weekly {
        let values = repeat.weekdays.clone();
        fields.push(Field::new("weekdays", env.t("field.weekdays"), Control::Weekdays { values }));
    }
    if matches!(repeat.kind, RepeatKind::Yearly) {
        fields.push(Field::new("month", env.t("field.month"), number(repeat.month, 12)));
    }
    if matches!(repeat.kind, RepeatKind::Monthly | RepeatKind::Yearly) {
        fields.push(Field::new("monthDay", env.t("field.month_day"), number(repeat.month_day, 31)));
    }
    fields
}

pub(crate) fn subtask_rows(env: &Env, todo: &Todo) -> Vec<Row> {
    let rows = todo.subtasks.iter().map(|subtask| {
        let title = [("title", &subtask.title as &dyn std::fmt::Display)];
        let (check, key) = if subtask.completed { ("circle-check", "row.uncheck") } else { ("circle", "row.check") };
        let active = todo.active_subtask.as_deref() == Some(subtask.id.as_str());
        let (play, play_key) = if active { ("square", "row.stop") } else { ("play", "row.start") };
        let ids = || (todo.id.clone(), subtask.id.clone());
        let mut line = row_item(subtask.id.as_str(), subtask.title.as_str());
        line = line.lead(Button::icon_only(check, env.tf(key, &title)).on(Act::Subtask(ids().0, ids().1)));
        if !subtask.completed && !todo.completed {
            line = line.trail(Button::icon_only(play, env.tf(play_key, &title)).on(Act::StartSubtask(ids().0, ids().1)));
        }
        line.trail(Button::icon_only("x", env.tf("subtask.remove", &title)).on(Act::DropSubtask(ids().0, ids().1)))
    });
    rows.collect()
}

fn subtasks(env: &Env, todo: &Todo) -> Stack {
    let mut block = column::<Node>([]);
    if todo.subtasks.is_empty() {
        block = block.push(text(env.t("subtask.empty")).dim());
    } else if todo.subtasks.len() <= 20 {
        block = block.push(fuyu_plugin::view::List::of(SUBTASK_LIST, subtask_rows(env, todo)));
    } else {
        block = block.push(list(SUBTASK_LIST, u32::try_from(todo.subtasks.len()).unwrap_or(u32::MAX)));
    }
    block
        .push(
            input("subtask", env.t("subtask.add"))
                .placeholder(env.t("subtask.placeholder"))
                .submit(Act::AddSubtask(todo.id.clone())),
        )
        .title(env.t("subtask.title"))
}

pub(crate) fn view(env: &Env, todo: &Todo, scheduled: bool, today: &str) -> Stack {
    let header = row([
        Node::from(Button::icon_only("arrow-left", env.t("back")).on(Act::Back)),
        text(todo.title.as_str()).bold().lines(2).grow().into(),
    ]);
    let sections = [
        Section { rows: main_fields(env, todo, scheduled, today), ..Section::default() },
        Section { title: env.t("field.repeat").to_owned(), rows: repeat_fields(env, todo), ..Section::default() },
    ];
    let mut page =
        column([Node::from(header), form(sections).on(Act::Field(todo.id.clone())).into(), subtasks(env, todo).into()]);
    if let Some(from) = todo.carried_from.as_deref() {
        page = page.push(text(env.tf("field.carried_from", &[("date", &page::date_label(env, from))])).dim());
    }
    let mut actions = Vec::new();
    if !scheduled && !todo.completed {
        let key = if todo.started_at.is_some() { "action.stop" } else { "action.start" };
        actions.push(button(env.t(key)).primary().on(Act::Start(todo.id.clone())));
    }
    actions.push(button(env.t("row.delete")).danger().confirm(env.t("action.delete_confirm")).on(Act::Remove(todo.id.clone())));
    page.push(row(actions))
}
