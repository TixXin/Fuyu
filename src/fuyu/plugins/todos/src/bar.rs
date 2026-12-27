use std::collections::BTreeSet;

use fuyu_plugin::Cx;
use fuyu_plugin::view::{Amount, Clock, IconSource, Level, Tone, Trail};

use crate::{Act, BAR, Todos, day, lock};

const OVERDUE_DAYS: i32 = 7;

fn overdue(todos: &Todos) -> usize {
    let core = lock(&todos.core);
    let from = day::add(&core.book.today, -OVERDUE_DAYS);
    let present: BTreeSet<&str> = core.book.live.iter().chain(&core.book.later).map(|todo| todo.id.as_str()).collect();
    let records = || core.book.past.range(from.clone()..core.book.today.clone()).flat_map(|(_, record)| record.iter());
    let finished: BTreeSet<&str> = records().filter(|todo| todo.completed).map(|todo| todo.id.as_str()).collect();
    records()
        .filter(|todo| !todo.completed)
        .map(|todo| todo.id.as_str())
        .filter(|id| !present.contains(id) && !finished.contains(id) && !core.book.gone.contains_key(*id))
        .collect::<BTreeSet<_>>()
        .len()
}

fn trail(todos: &Todos, cx: &Cx<Act>) -> Option<Trail> {
    let (current, open, total, done) = {
        let core = lock(&todos.core);
        let current = core.book.latest_started().cloned();
        let open: Vec<String> = core.book.live.iter().filter(|todo| !todo.completed).map(|todo| todo.title.clone()).collect();
        let done = core.book.live.len() - open.len();
        (current, open, core.book.live.len(), done)
    };
    let icon = Some(IconSource::Name("list-checks".into()));
    if let Some(todo) = current {
        let subtask = todo.active_subtask.as_deref().and_then(|active| todo.subtasks.iter().find(|one| one.id == active));
        let title = subtask.map_or_else(|| todo.title.clone(), |subtask| subtask.title.clone());
        let started = todo.started_at.filter(|_| cx.setting("showElapsed"));
        return Some(Trail::new()
            .with_icon(Some(IconSource::Name("circle-dot".into())))
            .with_name(cx.tf("bar.doing", &[("title", &title)]))
            .with_text(title)
            .with_time(started.map(|at| Clock::Elapsed(u64::try_from(at).unwrap_or(0))))
            .with_tone(Tone::Accent)
            .with_level(Level::Active));
    }
    let late = if cx.setting::<String>("ringScope") == "overdue" { overdue(todos) } else { 0 };
    let left = open.len() + late;
    if left == 0 {
        return None;
    }
    let name = cx.tf("bar.left", &[("n", &left)]);
    if cx.setting("rotateTodos") && !open.is_empty() {
        let title = open[todos.spin % open.len()].clone();
        return Some(Trail::new().with_icon(icon).with_text(title).with_name(name).with_level(Level::Ambient));
    }
    if !cx.setting::<bool>("showIdleTodoCount") {
        return None;
    }
    let style: String = cx.setting("barStyle");
    let progress = (style == "ring" && total > 0).then(|| {
        let share = f64::from(u32::try_from(done).unwrap_or(0)) / f64::from(u32::try_from(total).unwrap_or(1));
        Amount::Value(share as _)
    });
    let text = if style == "left" { name.clone() } else { left.to_string() };
    let tone = if late > 0 { Tone::Warn } else { Tone::Plain };
    Some(Trail::new().with_icon(icon).with_text(text).with_name(name).with_progress(progress).with_tone(tone).with_level(Level::Ambient))
}

pub(crate) fn place(todos: &Todos, cx: &mut Cx<Act>) {
    match trail(todos, cx) {
        Some(trail) => cx.trail(BAR, &trail),
        None => cx.hide_trail(BAR),
    }
}
