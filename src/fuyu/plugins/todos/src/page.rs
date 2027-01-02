use fuyu_contracts_planner::todos::Priority;
use fuyu_plugin::view::{
    Button, Clock, EmptyKind, List, Menu, Node, Opt, Stack, Tab as PageTab, Tone, badge, button, calendar, choice, column, empty,
    icon, input, menu, menu_item, popover, row, row_item, tabs, text, time_text, toast, toggle,
};
use fuyu_plugin::{Env, Row, Surface};

use crate::item::{Color, PRIORITIES, Todo, priority_id};
use crate::remind::deadline_stage;
use crate::settings::{Level, Rules};
use crate::{
    Act, DAYS_LIST, DONE_LIST, DoneShown, LIST, PROJECTS_LIST, REVIEW_LIST, SUBTASK_LIST, Sort, Tab, Todos, UPCOMING_LIST, day,
    detail, history, lock,
};

const INLINE: usize = 20;
const MINUTE: i64 = 60_000;

pub(crate) fn listed(id: &str, rows: impl FnOnce() -> Vec<Row>) -> List {
    let rows = rows();
    if rows.len() <= INLINE {
        List::of(id, rows)
    } else {
        fuyu_plugin::view::list(id, u32::try_from(rows.len()).unwrap_or(u32::MAX))
    }
}

pub(crate) fn weekday_name(env: &Env, date: &str) -> String {
    env.t(&format!("week.{}", day::weekday(date))).to_owned()
}

pub(crate) fn date_label(env: &Env, date: &str) -> String {
    format!("{} {}", date.get(5..).unwrap_or(date), weekday_name(env, date))
}

fn matches(filter: Option<&str>, todo: &Todo) -> bool {
    match filter {
        None => true,
        Some("") => todo.project.is_none(),
        Some(name) => todo.project.as_deref() == Some(name),
    }
}

fn rank(priority: Option<&Priority>) -> u8 {
    match priority {
        Some(Priority::High) => 0,
        Some(Priority::Medium) => 1,
        Some(Priority::Low) => 2,
        _ => 3,
    }
}

pub(crate) fn arranged(todos: &Todos, filter: Option<&str>) -> Vec<Todo> {
    let core = lock(&todos.core);
    let mut list: Vec<Todo> = core.book.live.iter().filter(|todo| matches(filter, todo)).cloned().collect();
    match todos.sort {
        Sort::Manual => {}
        Sort::Priority => list.sort_by_key(|todo| rank(todo.priority.as_ref())),
        Sort::Newest => list.sort_by_key(|todo| std::cmp::Reverse(todo.created_at)),
    }
    list
}

pub(crate) fn priority_badge(env: &Env, priority: &Priority) -> Node {
    let tone = match priority {
        Priority::High => Tone::Danger,
        Priority::Medium => Tone::Warn,
        Priority::Low => Tone::Info,
        _ => Tone::Dim,
    };
    badge(env.t(&format!("priority.{}", priority_id(priority)))).tone(tone).into()
}

fn color_tone(color: Color) -> Tone {
    match color {
        Color::Red => Tone::Danger,
        Color::Orange | Color::Yellow => Tone::Warn,
        Color::Green => Tone::Good,
        Color::Blue => Tone::Info,
        Color::Purple => Tone::Accent,
    }
}

fn time_tone(todos: &Todos, rules: &Rules, today: &str, todo: &Todo, now: i64) -> Tone {
    let at = todo.due_time().and_then(|(hour, minute)| day::instant(today, hour, minute, rules.day_start, todos.offset));
    let Some(at) = at.filter(|_| rules.timed && !todo.completed) else {
        return Tone::Dim;
    };
    let (tone, level) = if now >= at + rules.overdue_minutes * MINUTE {
        (Tone::Danger, rules.overdue_level)
    } else if now >= at {
        (Tone::Warn, rules.due_level)
    } else if now >= at - rules.approaching_minutes * MINUTE {
        (Tone::Accent, rules.approaching_level)
    } else {
        return Tone::Dim;
    };
    if level > Level::Off { tone } else { Tone::Dim }
}

fn deadline_badge(env: &Env, rules: &Rules, today: &str, todo: &Todo) -> Option<Node> {
    let deadline = todo.deadline.as_deref().filter(|date| day::valid(date))?;
    let left = day::between(today, deadline);
    let label = if left < 0 {
        env.tf("deadline.past", &[("n", &-left)])
    } else if left == 0 {
        env.t("deadline.today").to_owned()
    } else if left == 1 {
        env.t("deadline.tomorrow").to_owned()
    } else if left <= 6 {
        env.tf("deadline.on", &[("date", &weekday_name(env, deadline))])
    } else {
        env.tf("deadline.on", &[("date", &&deadline[5..])])
    };
    let tone = if todo.completed || !rules.deadline {
        Tone::Dim
    } else {
        match deadline_stage(left, rules) {
            Some(("overdue", level)) if level > Level::Off => Tone::Danger,
            Some(("due", level)) if level > Level::Off => Tone::Warn,
            Some(("approaching", level)) if level > Level::Off => Tone::Accent,
            _ => Tone::Dim,
        }
    };
    Some(badge(label).tone(tone).into())
}

fn row_menu(env: &Env, todo: &Todo, scheduled: bool) -> Menu {
    let priorities = PRIORITIES
        .into_iter()
        .map(|priority| {
            let id = priority_id(&priority);
            menu_item(format!("priority-{id}"), env.t(&format!("priority.{id}")))
                .on(Act::Priority(todo.id.clone(), id.to_owned()))
        })
        .chain([menu_item("priority-none", env.t("priority.none")).on(Act::Priority(todo.id.clone(), String::new()))]);
    let when = if scheduled {
        menu_item("today", env.t("row.today")).icon("sun").on(Act::Today(todo.id.clone()))
    } else {
        menu_item("tomorrow", env.t("row.tomorrow")).icon("sunrise").disabled(todo.completed).on(Act::Postpone(todo.id.clone()))
    };
    menu(
        env.tf("row.menu", &[("title", &todo.title)]),
        [
            menu_item("rename", env.t("row.rename")).icon("pencil").renames(),
            menu_item("priority", env.t("field.priority")).icon("flag").inside("", priorities),
            when,
            menu_item("delete", env.t("row.delete")).icon("trash-2").shortcut("Delete").danger().on(Act::Remove(todo.id.clone())),
        ],
    )
}

fn todo_row(todos: &Todos, env: &Env, rules: &Rules, today: &str, todo: &Todo, scheduled: bool) -> Row {
    let now = crate::now(env);
    let title = [("title", &todo.title as &dyn std::fmt::Display)];
    let mut line = row_item(todo.id.as_str(), todo.title.as_str()).on(Act::Open(todo.id.clone()));
    if !scheduled {
        let (name, key) = if todo.completed { ("circle-check", "row.uncheck") } else { ("circle", "row.check") };
        line = line.lead(Button::icon_only(name, env.tf(key, &title)).on(Act::Check(todo.id.clone())));
    }
    if let Some(color) = todo.color {
        line = line.meta(icon("circle-dot").tone(color_tone(color)).name(env.t(&format!("color.{}", color.id()))));
    }
    if let Some(priority) = &todo.priority {
        line = line.meta(priority_badge(env, priority));
    }
    if let Some(project) = &todo.project {
        line = line.meta(badge(project.as_str()));
    }
    if let Some(time) = todo.time_key() {
        let tone = if scheduled { Tone::Dim } else { time_tone(todos, rules, today, todo, now) };
        line = line.meta(text(time).tone(tone));
    }
    if let Some(node) = deadline_badge(env, rules, today, todo) {
        line = line.meta(node);
    }
    if let Some(from) = todo.carried_from.as_deref().filter(|_| env.setting("showCarriedDays")) {
        let days = day::between(from, today);
        if days > 1 {
            line = line.meta(text(env.tf("row.carried", &[("n", &days)])).dim());
        }
    }
    if let Some(started) = todo.started_at.filter(|_| todo.started() && env.setting("showElapsed")) {
        line = line.meta(time_text(Clock::Elapsed(u64::try_from(started).unwrap_or(0))).tone(Tone::Accent));
    }
    if !todo.subtasks.is_empty() {
        line = line.meta(text(format!("{}/{}", todo.subtasks_done(), todo.subtasks.len())).dim());
    }
    if todo.focus_minutes > 0 {
        line = line.meta(text(env.tf("row.focus", &[("n", &todo.focus_minutes)])).dim());
    }
    if todo.repeat.is_some() {
        line = line.meta(icon("repeat").name(env.t("row.repeats")));
    }
    if !todo.note.is_empty() {
        line = line.meta(icon("sticky-note").name(env.t("row.has_note")));
    }
    if !scheduled && !todo.completed {
        let (name, key) = if todo.started_at.is_some() { ("square", "row.stop") } else { ("play", "row.start") };
        line = line.keeps(1).trail(Button::icon_only(name, env.tf(key, &title)).on(Act::Start(todo.id.clone())));
    }
    if todos.expand && !todo.completed && !todo.subtasks.is_empty() {
        let toggles = todo.subtasks.iter().map(|subtask| {
            toggle(subtask.title.as_str(), subtask.completed).on(Act::Subtask(todo.id.clone(), subtask.id.clone()))
        });
        line = line.extra(column(toggles));
    }
    line.menu(row_menu(env, todo, scheduled))
}

fn today_grouped(todos: &Todos, env: &Env, done_only: bool) -> (Vec<Row>, Vec<(String, String, u32)>) {
    let (rules, today, names) = {
        let core = lock(&todos.core);
        (core.rules.clone(), core.book.today.clone(), core.book.projects.clone())
    };
    let shown: Vec<Todo> = arranged(todos, todos.screen.filter.as_deref())
        .into_iter()
        .filter(|todo| match todos.done {
            DoneShown::Inline => !done_only,
            DoneShown::Fold | DoneShown::Hide => todo.completed == done_only,
        })
        .collect();
    if done_only || todos.screen.filter.is_some() || names.is_empty() {
        let rows = shown.iter().map(|todo| todo_row(todos, env, &rules, &today, todo, false)).collect();
        return (rows, Vec::new());
    }
    let mut rows = Vec::with_capacity(shown.len());
    let mut groups = Vec::new();
    for name in &names {
        let before = rows.len();
        for todo in shown.iter().filter(|todo| todo.project.as_deref() == Some(name.as_str())) {
            rows.push(todo_row(todos, env, &rules, &today, todo, false));
        }
        let count = u32::try_from(rows.len() - before).unwrap_or(u32::MAX);
        groups.push((format!("#{name}"), name.clone(), count));
    }
    let before = rows.len();
    for todo in shown.iter().filter(|todo| todo.project.as_deref().is_none_or(|name| !names.iter().any(|known| known == name))) {
        rows.push(todo_row(todos, env, &rules, &today, todo, false));
    }
    let count = u32::try_from(rows.len() - before).unwrap_or(u32::MAX);
    groups.push(("inbox".to_owned(), env.t("filter.inbox").to_owned(), count));
    (rows, groups)
}

fn today_rows(todos: &Todos, env: &Env, done_only: bool) -> Vec<Row> {
    today_grouped(todos, env, done_only).0
}

fn project_rows(todos: &Todos, env: &Env) -> Vec<Row> {
    let (names, pinned) = {
        let core = lock(&todos.core);
        (core.book.projects.clone(), core.book.pinned.clone())
    };
    names
        .into_iter()
        .map(|name| {
            let is_pinned = pinned.contains(&name);
            let label = [("name", &name as &dyn std::fmt::Display)];
            let (pin_icon, pin_key) = if is_pinned { ("pin-off", "project.unpin") } else { ("pin", "project.pin") };
            row_item(name.as_str(), name.as_str())
                .trail(Button::icon_only(pin_icon, env.tf(pin_key, &label)).on(Act::PinProject(name.clone())))
                .trail(Button::icon_only("arrow-up", env.tf("project.up", &label)).on(Act::ShiftProject(name.clone(), -1)))
                .trail(Button::icon_only("x", env.tf("project.remove", &label)).on(Act::DropProject(name)))
        })
        .collect()
}

fn upcoming_rows(todos: &Todos, env: &Env) -> Vec<Row> {
    let (rules, today, later) = {
        let core = lock(&todos.core);
        (core.rules.clone(), core.book.today.clone(), core.book.later.clone())
    };
    later.iter().map(|todo| todo_row(todos, env, &rules, &today, todo, true)).collect()
}

pub(crate) fn rows(todos: &Todos, list: &str, env: &Env) -> Vec<Row> {
    match list {
        LIST => today_rows(todos, env, false),
        DONE_LIST => today_rows(todos, env, true),
        UPCOMING_LIST => upcoming_rows(todos, env),
        DAYS_LIST => history::day_rows(todos, env),
        REVIEW_LIST => history::review_rows(todos, env),
        SUBTASK_LIST => {
            let open = todos.screen.open.as_deref().and_then(|id| lock(&todos.core).book.find(id).cloned());
            open.map_or_else(Vec::new, |todo| detail::subtask_rows(env, &todo))
        }
        PROJECTS_LIST => project_rows(todos, env),
        _ => Vec::new(),
    }
}

fn view_menu(todos: &Todos, env: &Env) -> Menu {
    let sorts = [(Sort::Manual, "manual"), (Sort::Priority, "priority"), (Sort::Newest, "newest")].map(|(sort, id)| {
        menu_item(format!("sort-{id}"), env.t(&format!("sort.{id}"))).checked(todos.sort == sort).on(Act::Sort(sort))
    });
    let shown = [(DoneShown::Fold, "fold"), (DoneShown::Inline, "inline"), (DoneShown::Hide, "hide")].map(|(shown, id)| {
        menu_item(format!("done-{id}"), env.t(&format!("done.{id}"))).checked(todos.done == shown).on(Act::Show(shown))
    });
    menu(
        env.t("menu.more"),
        [
            menu_item("expand", env.t("menu.expand")).checked(todos.expand).stays().on(Act::Expand),
            menu_item("export", env.t("menu.export")).icon("download").on(Act::Export),
            menu_item("digest", env.t("menu.digest")).icon("notebook-pen").on(Act::Digest),
        ],
    )
    .group(env.t("menu.sort"), sorts)
    .group(env.t("menu.done"), shown)
}

fn projects(todos: &Todos, env: &Env, names: &[String]) -> Node {
    let mut panel = column([Node::from(
        input("project", env.t("project.new")).placeholder(env.t("project.placeholder")).submit(Act::AddProject),
    )]);
    if !names.is_empty() {
        panel = panel.push(listed(PROJECTS_LIST, || project_rows(todos, env)).sorts(Act::MoveProject));
        panel = panel.push(
            button(env.t("project.reset"))
                .danger()
                .confirm(env.t("project.reset_confirm"))
                .on(Act::ResetProjects),
        );
    }
    popover(env.t("project.manage"), button(env.t("project.manage")).icon("tag"), panel).into()
}

fn date_picker(todos: &Todos, env: &Env, today: &str) -> Node {
    let trigger = match todos.screen.draft_date.as_deref() {
        Some(date) => button(date_label(env, date)).icon("calendar"),
        None => Button::icon_only("calendar", env.t("today.pick_date")),
    };
    let selected = todos.screen.draft_date.as_deref().unwrap_or(today);
    let mut panel = column([Node::from(
        calendar(env.t("today.pick_date"))
            .today(today)
            .selected(selected)
            .compact()
            .between(today, "")
            .on_pick(Act::PickDate),
    )]);
    if todos.screen.draft_date.is_some() {
        panel = panel.push(button(env.t("today.clear_date")).on(Act::ClearDate));
    }
    popover(env.t("today.pick_date"), trigger, panel).into()
}

fn today(todos: &Todos, env: &Env, mut page: Stack) -> Stack {
    let (names, today, total, done) = {
        let core = lock(&todos.core);
        let done = core.book.live.iter().filter(|todo| todo.completed).count();
        (core.book.projects.clone(), core.book.today.clone(), core.book.live.len(), done)
    };
    page = page.push(row([
        Node::from(
            column([Node::from(input("new", env.t("today.add")).placeholder(env.t("today.placeholder")).submit(Act::Add))])
                .grow(),
        ),
        date_picker(todos, env, &today),
    ]));
    if !names.is_empty() {
        let options = [Opt::new("all", env.t("filter.all")), Opt::new("inbox", env.t("filter.inbox"))]
            .into_iter()
            .chain(names.iter().map(|name| Opt::new(format!("#{name}"), name.clone())));
        let picked = match todos.screen.filter.as_deref() {
            None => "all".to_owned(),
            Some("") => "inbox".to_owned(),
            Some(name) => format!("#{name}"),
        };
        page = page.push(choice(env.t("filter.name"), options).pick(picked).on(Act::Filter));
    }
    page = page.push(row([
        Node::from(text(env.tf("today.progress", &[("done", &done), ("total", &total)])).dim().grow()),
        projects(todos, env, &names),
        view_menu(todos, env).into(),
    ]));
    let draggable = env.setting("enableTodoReorder") && todos.sort != Sort::Newest && todos.screen.filter.is_none();
    let (open, groups) = today_grouped(todos, env, false);
    let finished = if todos.done == DoneShown::Fold { today_rows(todos, env, true) } else { Vec::new() };
    if open.is_empty() && finished.is_empty() {
        return page.push(empty(env.t(if total == 0 { "today.empty" } else { "today.all_done" })));
    }
    let has_open = !open.is_empty();
    let mut list = listed(LIST, || open).empty(empty(env.t("today.all_done")));
    let grouped = has_open && !groups.is_empty();
    if grouped {
        for (id, title, count) in groups {
            list = list.group(id, title, count);
        }
    }
    if draggable {
        list = if grouped { list.crosses(Act::Move) } else { list.sorts(Act::Move) };
    }
    page = page.push(list.renames(Act::Rename));
    if !finished.is_empty() {
        let title = env.tf("today.done", &[("n", &finished.len())]);
        page = page.push(
            column([
                Node::from(listed(DONE_LIST, || finished).renames(Act::Rename)),
                button(env.t("today.clear")).danger().confirm(env.t("today.clear_confirm")).on(Act::ClearDone).into(),
            ])
            .title(title)
            .foldable("done", false),
        );
    }
    page
}

fn upcoming(todos: &Todos, env: &Env, page: Stack) -> Stack {
    let dates: Vec<String> = lock(&todos.core).book.later.iter().filter_map(|todo| todo.planned.clone()).collect();
    if dates.is_empty() {
        return page.push(empty(env.t("upcoming.empty")));
    }
    let mut list = listed(UPCOMING_LIST, || upcoming_rows(todos, env)).renames(Act::Rename);
    let mut from = 0;
    while from < dates.len() {
        let size = dates[from..].iter().take_while(|date| **date == dates[from]).count();
        list = list.group(dates[from].as_str(), date_label(env, &dates[from]), u32::try_from(size).unwrap_or(u32::MAX));
        from += size;
    }
    page.push(list)
}

fn bar(todos: &Todos, env: &Env) -> Node {
    let (open, later) = {
        let core = lock(&todos.core);
        (core.book.open_count(), core.book.later.len())
    };
    let tab = |id: &str, key: &str, count: usize| PageTab::new()
        .with_id(id.into())
        .with_label(env.t(key).into())
        .with_count(u32::try_from(count).ok().filter(|count| *count > 0));
    let active = match todos.screen.tab {
        Tab::Today => "today",
        Tab::Upcoming => "upcoming",
        Tab::History => "history",
    };
    let mut items = vec![tab("today", "tab.today", open)];
    if later > 0 || todos.screen.tab == Tab::Upcoming {
        items.push(tab("upcoming", "tab.upcoming", later));
    }
    items.push(tab("history", "tab.history", 0));
    tabs(active, items).on(Act::Tab).into()
}

fn problem(todos: &Todos, env: &Env) -> Option<Node> {
    let key = todos.screen.problem?;
    let line = text(env.t(key)).tone(Tone::Warn);
    if key == "problem.write" {
        return Some(row([Node::from(line.grow()), button(env.t("retry")).on(Act::Retry).into()]).into());
    }
    Some(line.into())
}

pub(crate) fn view(todos: &Todos, _surface: &Surface, env: &Env) -> Node {
    if !todos.ready() {
        return match todos.screen.problem {
            Some(key) => empty(env.t(key)).kind(EmptyKind::Failed).action(button(env.t("retry")).on(Act::Retry)).into(),
            None => empty(env.t("loading")).kind(EmptyKind::Loading).into(),
        };
    }
    let open = todos.screen.open.as_deref().and_then(|id| {
        let core = lock(&todos.core);
        let scheduled = core.book.is_scheduled(id);
        core.book.find(id).map(|todo| (todo.clone(), scheduled, core.book.today.clone()))
    });
    let mut page = if let Some((todo, scheduled, today)) = open {
        detail::view(env, &todo, scheduled, &today)
    } else if let Some(date) = &todos.screen.review {
        history::review(todos, env, date)
    } else {
        let mut page = column([bar(todos, env)]);
        if let Some(node) = problem(todos, env) {
            page = page.push(node);
        }
        if let Some(path) = &todos.screen.saved_to {
            page = page.push(text(env.tf("saved_to", &[("path", path)])).dim().lines(1));
        }
        match todos.screen.tab {
            Tab::Today => today(todos, env, page),
            Tab::Upcoming => upcoming(todos, env, page),
            Tab::History => history::view(todos, env, page),
        }
    };
    if let Some((number, removed)) = &todos.screen.removed {
        let message = env.tf("toast.removed", &[("title", &removed.todo.title)]);
        page = page.push(toast(format!("removed-{number}"), message).undo(Act::Undo).gone(Act::Gone).seconds(6));
    }
    page.padded().into()
}
