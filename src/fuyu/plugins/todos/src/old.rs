use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::{Pace, Timer, TimerV1};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Contents, Read};
use serde_json::{Map, Value};

use crate::book::Book;
use crate::day;
use crate::export::{Disk, DiskV1};
use crate::item::{Color, RepeatKind, Todo, clean_project, priority_from};
use crate::repeat::Marks;
use crate::settings::Rules;
use crate::{Act, DoneShown, Sort, Todos, lock};

const FILES: [&str; 2] = ["todos.json", "todos.json.bak"];
const PIECE: u64 = 1 << 20;
const KEPT_DAYS: [i64; 3] = [90, 180, 365];
const KEYS: [&str; 3] = ["fuyu-settings", "fuyu-todo-prefs", "fuyu-save-directory"];
const RING: [&str; 1] = ["plugins-v3/data/@fuyu/todo-ring/todo-ring.json"];
const DIGEST: [&str; 1] = ["plugins-v3/data/@fuyu/todo-digest/todo-digest.json"];
const BOARD: [&str; 4] = ["showIdleTodoCount", "enableTodoReorder", "rotateTodos", "todoRotationSeconds"];
const PREFS: [&str; 30] = [
    "showElapsed",
    "inlineSyntax",
    "insertPosition",
    "dayStartHour",
    "markdownPriority",
    "markdownElapsed",
    "markdownProject",
    "markdownSubtasks",
    "markdownNote",
    "archiveRetentionDays",
    "autoCompleteFromSubtasks",
    "focusTimerEnabled",
    "focusTimerMinutes",
    "timedReminderEnabled",
    "timedApproachingMinutes",
    "timedOverdueMinutes",
    "dueReminderScope",
    "wrapUpReminderEnabled",
    "wrapUpReminderTime",
    "defaultProject",
    "defaultPriority",
    "recurrenceHolidayAware",
    "showWeekSummary",
    "showCarriedDays",
    "deadlineReminderEnabled",
    "deadlineApproachingDays",
    "deadlineOverdueDays",
    "approachingAlertLevel",
    "dueAlertLevel",
    "overdueAlertLevel",
];
const DIGESTS: [(&str, &str); 7] = [
    ("autoWrite", "digestAuto"),
    ("autoTime", "digestTime"),
    ("scope", "digestScope"),
    ("format", "digestFormat"),
    ("replace", "digestReplace"),
    ("writeWhenDone", "digestWhenDone"),
    ("notify", "digestNotify"),
];
const CHOICES: [(&str, &str); 16] = [
    ("insertPosition", "top bottom"),
    ("dayStartHour", "0 2 3 4 5 6"),
    ("archiveRetentionDays", "0 90 180 365"),
    ("timedApproachingMinutes", "5 10 15 30 60"),
    ("timedOverdueMinutes", "5 10 15 30 60"),
    ("dueReminderScope", "off high highMedium all"),
    ("defaultPriority", "none high medium low"),
    ("deadlineApproachingDays", "1 2 3 7"),
    ("deadlineOverdueDays", "1 2 3 7"),
    ("approachingAlertLevel", "off weak strong"),
    ("dueAlertLevel", "off weak strong"),
    ("overdueAlertLevel", "off weak strong"),
    ("barStyle", "count ring left"),
    ("ringScope", "today overdue"),
    ("digestScope", "open openCount all"),
    ("digestFormat", "list checkbox"),
];

fuyu_plugin::service! {
    pub(crate) trait Before as BeforeV1 = "legacy/v1" {
        async fn home(()) -> Value;
        async fn settings(Value) -> Value;
        async fn adopt_settings(Value) -> Value;
    }
}

pub type Keys = Value;

pub struct Found {
    pub book: Option<Book>,
    pub keys: Keys,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old file cannot be understood")
}

async fn read(fs: &dyn Disk, home: &str, names: &[&str]) -> Result<Option<String>, Failure> {
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return Ok(None);
    }
    for name in names {
        let path = format!("{home}/{name}");
        let mut text = Text::default();
        loop {
            let request = Read::new(path.clone()).with_offset(text.read()).with_length(Some(PIECE)).with_blob(false);
            match fs.read(Caller::default(), request).await {
                Ok(Contents { content: Content::Bytes(Bytes(more)), size, .. }) => {
                    if text.add(&more, size).ok_or_else(unreadable)? {
                        return Ok(Some(text.done()));
                    }
                }
                Ok(_) => return Err(unreadable()),
                Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => break,
                Err(failure) => return Err(failure),
            }
        }
    }
    Ok(None)
}

async fn ask(legacy: &dyn Before) -> Result<Option<(String, Keys)>, Failure> {
    let home = legacy.home(Caller::default(), ()).await?;
    let Some(home) = home["path"].as_str() else {
        return Ok(None);
    };
    let mut settings = legacy.settings(Caller::default(), serde_json::json!({ "keys": KEYS })).await?;
    Ok((settings["complete"] == true).then(|| (home.to_owned(), settings["values"].take())))
}

async fn kept(fs: &dyn Disk, home: &str, name: &[&str]) -> Value {
    let text = read(fs, home, name).await.ok().flatten().unwrap_or_default();
    serde_json::from_str(&text).unwrap_or_default()
}

async fn fetch(legacy: Arc<dyn Before>, fs: Arc<dyn Disk>, timer: Arc<dyn Timer>) -> Result<Option<Found>, Failure> {
    let asked = ask(&*legacy).await.inspect_err(|failure| eprintln!("the old home was not told: {}", failure.code));
    let Ok(Some((home, keys))) = asked else {
        return Ok(None);
    };
    let Some(file) = read(&*fs, &home, &FILES).await? else {
        return Ok(None);
    };
    let ring = kept(&*fs, &home, &RING).await;
    let digest = kept(&*fs, &home, &DIGEST).await;
    let choices = Value::Object(carried(&keys, &ring, &digest));
    if let Err(failure) = legacy.adopt_settings(Caller::default(), choices).await {
        eprintln!("the old settings were not carried over: {}", failure.code);
        return Ok(None);
    }
    let book = parse(&file, timer).await;
    Ok(Some(Found { book, keys }))
}

fn fit(key: &str, value: &Value) -> Option<Value> {
    if let Some((_, allowed)) = CHOICES.iter().find(|(known, _)| *known == key) {
        let text = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        return allowed.split(' ').any(|one| one == text).then_some(Value::String(text));
    }
    let between = |least: f64, most: f64| value.as_f64().map(|number| Value::from(number.clamp(least, most) as i64));
    match key {
        "todoRotationSeconds" => between(1.0, 3600.0),
        "focusTimerMinutes" => between(5.0, 120.0),
        "wrapUpReminderTime" | "digestTime" => value.as_str().and_then(day::clock).map(|_| value.clone()),
        "defaultProject" => value.as_str().and_then(clean_project).map(Value::String),
        _ => (!value.is_null()).then(|| value.clone()),
    }
}

fn carried(keys: &Keys, ring: &Value, digest: &Value) -> Map<String, Value> {
    let prefs = object(keys, "fuyu-todo-prefs");
    let settings = object(keys, "fuyu-settings");
    let mut new = Map::new();
    let mut put = |key: &str, value: &Value| {
        if let Some(value) = fit(key, value) {
            new.insert(key.to_owned(), value);
        }
    };
    for key in PREFS {
        put(key, &prefs[key]);
    }
    for key in BOARD {
        put(key, &settings[key]);
    }
    for (before, key) in DIGESTS {
        put(key, &digest["settings"][before]);
    }
    let bar = &ring["settings"];
    if bar.is_object() && bar["showInBar"] != false {
        put("barStyle", &Value::from(if bar["barStyle"] == "left" { "left" } else { "ring" }));
        put("ringScope", &bar["scope"]);
    }
    new.insert("carryOverIncompleteTodos".to_owned(), Value::Bool(carries(&settings)));
    if let Some(folder) = keys["fuyu-save-directory"].as_str() {
        new.insert("saveDirectory".to_owned(), Value::from(folder));
    }
    let lead = prefs["timedReminderLeadMinutes"].as_i64().filter(|lead| [5, 10, 15, 30].contains(lead));
    if let Some(lead) = lead {
        let minutes = lead.to_string();
        for (key, value) in [("timedApproachingMinutes", minutes.as_str()), ("approachingAlertLevel", "strong"), ("dueAlertLevel", "weak")] {
            new.entry(key).or_insert_with(|| Value::from(value));
        }
    }
    if prefs["deadlineReminder"] == "off" {
        new.entry("deadlineReminderEnabled").or_insert(Value::Bool(false));
    }
    new
}

fn todo(value: &Value) -> Option<Todo> {
    let mut item = Map::new();
    for (key, value) in value.as_object()? {
        let kept = match key.as_str() {
            "entityId" | "spawned" => false,
            "priority" => value.as_str().and_then(priority_from).is_some(),
            "color" => Color::ALL.iter().any(|color| value.as_str() == Some(color.id())),
            "recurrence" => RepeatKind::ALL.iter().any(|kind| value["kind"].as_str() == Some(kind.id())),
            _ => !value.is_null(),
        };
        if !kept {
            continue;
        }
        let whole = matches!(key.as_str(), "createdAt" | "startedAt" | "focusedAt");
        let value = match value.as_f64() {
            Some(number) if whole => Value::from(number as i64),
            _ => value.clone(),
        };
        item.insert(key.clone(), value);
    }
    let mut todo: Todo = serde_json::from_str(&serde_json::to_string(&item).ok()?).ok()?;
    todo.title = todo.title.trim().to_owned();
    todo.project = todo.project.as_deref().and_then(clean_project);
    (!todo.id.is_empty() && !todo.title.is_empty()).then_some(todo)
}

fn origin(value: &Value, date: &str, id: String) -> String {
    match value["entityId"].as_str().filter(|origin| !origin.is_empty()) {
        Some(origin) => origin.to_owned(),
        None => id.strip_suffix(&format!("@{date}")).map(str::to_owned).unwrap_or(id),
    }
}

fn part<'a>(parts: &[(String, &'a str)], name: &str) -> Option<&'a str> {
    parts.iter().rfind(|(known, _)| known == name).map(|(_, value)| *value)
}

async fn listed(from: &str, pace: &mut Pace) -> Option<Vec<Todo>> {
    let mut list = Vec::new();
    for raw in items(from, pace).await? {
        list.push(todo(&serde_json::from_str(raw).ok()?)?);
        pace.spend(raw.len()).await;
    }
    Some(list)
}

pub async fn parse(text: &str, timer: Arc<dyn Timer>) -> Option<Book> {
    let mut pace = Pace::new(timer);
    let file = fields(text.trim_start_matches('\u{feff}'), &mut pace).await?;
    if !matches!(part(&file, "version")?, "1" | "2") {
        return None;
    }
    let today: String = serde_json::from_str(part(&file, "date")?).ok()?;
    if !(today.is_empty() || day::valid(&today)) {
        return None;
    }
    let mut book = Book { today, ..Book::default() };
    book.live = listed(part(&file, "todos")?, &mut pace).await?;
    book.later = listed(part(&file, "scheduled")?, &mut pace).await?;
    if !book.later.iter().all(|todo| todo.planned.as_deref().is_some_and(day::valid)) {
        return None;
    }
    let mut days: BTreeMap<String, (Vec<Todo>, BTreeSet<String>)> = BTreeMap::new();
    for archive in items(part(&file, "archives")?, &mut pace).await? {
        let archive = fields(archive, &mut pace).await?;
        let date: String = serde_json::from_str(part(&archive, "date")?).ok()?;
        if !day::valid(&date) {
            return None;
        }
        for raw in items(part(&archive, "todos")?, &mut pace).await? {
            let value: Value = serde_json::from_str(raw).ok()?;
            let mut todo = todo(&value)?;
            todo.id = origin(&value, &date, todo.id);
            let (record, ids) = days.entry(date.clone()).or_default();
            if ids.insert(todo.id.clone()) {
                record.push(todo);
            }
            pace.spend(raw.len()).await;
        }
    }
    book.past = days.into_iter().map(|(date, (record, _))| (date, Arc::new(record))).collect();
    let removed = match part(&file, "tombstones") {
        Some(raw) => items(raw, &mut pace).await.unwrap_or_default(),
        None => Vec::new(),
    };
    for raw in removed {
        let stone: Value = serde_json::from_str(raw).unwrap_or_default();
        if let Some(id) = stone["id"].as_str().filter(|id| !id.is_empty()) {
            book.gone.insert(id.to_owned(), book.today.clone());
        }
        pace.spend(raw.len()).await;
    }
    pace.rest().await;
    Some(book)
}

fn object(keys: &Keys, key: &str) -> Value {
    keys[key].as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn carries(settings: &Value) -> bool {
    settings["carryOverIncompleteTodos"].as_bool().unwrap_or_else(|| settings.is_object())
}

pub fn take(book: &mut Book, mut old: Book, keys: &Keys, marks: &Marks) {
    let prefs = object(keys, "fuyu-todo-prefs");
    let settings = object(keys, "fuyu-settings");
    let rules = Rules {
        carry_over: carries(&settings),
        keep_days: prefs["archiveRetentionDays"]
            .as_i64()
            .filter(|days| KEPT_DAYS.contains(days))
            .and_then(|days| i32::try_from(days).ok())
            .unwrap_or_default(),
        ..Rules::default()
    };
    let removed = std::mem::take(&mut old.gone);
    let since = if book.today.is_empty() { old.today.clone() } else { book.today.clone() };
    if !book.today.is_empty() {
        let at = day::wall(&old.today, 0, 0, 0).unwrap_or_default();
        old.roll(&book.today, &rules, marks, at);
    }
    let listed = settings["todoProjects"].as_array().map_or(&[][..], Vec::as_slice);
    for pinned in [true, false] {
        for project in listed {
            if project["pinned"].as_bool().unwrap_or_default() == pinned
                && let Some(name) = project["name"].as_str()
                && let Some(kept) = book.keep_project(name)
                && pinned
            {
                book.pinned.insert(kept);
            }
        }
    }
    let mut known: BTreeSet<String> = book.gone.keys().cloned().collect();
    let filed = book.past.values().flat_map(|record| record.iter());
    known.extend(book.live.iter().chain(&book.later).chain(filed).map(|todo| todo.id.clone()));
    for (from, later) in [(old.live, false), (old.later, true)] {
        for todo in from {
            if !known.insert(todo.id.clone()) {
                continue;
            }
            if let Some(project) = &todo.project {
                book.keep_project(project);
            }
            if later { &mut book.later } else { &mut book.live }.push(todo);
        }
    }
    for (date, todos) in old.past {
        if todos.is_empty() {
            continue;
        }
        let Some(held) = book.past.get_mut(&date) else {
            book.past.insert(date, todos);
            continue;
        };
        let ids: BTreeSet<&str> = held.iter().map(|todo| todo.id.as_str()).collect();
        let fresh: Vec<Todo> = todos.iter().filter(|todo| !ids.contains(todo.id.as_str())).cloned().collect();
        if !fresh.is_empty() {
            Arc::make_mut(held).extend(fresh);
        }
    }
    let filed = book.past.values().flat_map(|record| record.iter());
    let here: BTreeSet<&str> = book.live.iter().chain(&book.later).chain(filed).map(|todo| todo.id.as_str()).collect();
    let removed: Vec<String> = removed.into_keys().filter(|id| !here.contains(id.as_str())).collect();
    for id in removed {
        book.gone.entry(id).or_insert_with(|| since.clone());
    }
    book.sort_later();
    book.imported = true;
}

#[derive(Default)]
pub struct Moved {
    pub brought: bool,
    pub landed: bool,
    asked: bool,
}

impl Todos {
    pub(crate) fn start_afresh(&mut self, cx: &mut Cx<Act>) {
        let wanted = self.old.brought && self.old.landed && self.screen.problem != Some("problem.write");
        if wanted != self.old.asked {
            self.old.asked = wanted;
            cx.start_afresh(wanted);
        }
    }

    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if lock(&self.core).book.imported {
            return;
        }
        cx.run(fetch(cx.service::<BeforeV1>(), cx.service::<DiskV1>(), cx.service::<TimerV1>()), Act::OldRead);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>) {
        let old = match found {
            Ok(None) => return,
            Ok(Some(found)) => found.book.map(|old| (old, found.keys)),
            Err(failure) => {
                eprintln!("the old todos could not be read: {}", failure.code);
                None
            }
        };
        let Some((old, keys)) = old else {
            self.screen.problem = Some("problem.old");
            return;
        };
        let mut guard = lock(&self.core);
        let core = &mut *guard;
        if core.book.imported {
            return;
        }
        self.old.brought = !(old.live.is_empty() && old.later.is_empty() && old.past.is_empty());
        take(&mut core.book, old, &keys, &core.marks);
        let prefs = object(&keys, "fuyu-todo-prefs");
        if self.sort == Sort::default() {
            self.sort = match prefs["sortBy"].as_str() {
                Some("priority") => Sort::Priority,
                Some("createdDesc") => Sort::Newest,
                _ => Sort::default(),
            };
        }
        if self.done == DoneShown::default() {
            self.done = match prefs["doneDisplay"].as_str() {
                Some("inline") => DoneShown::Inline,
                Some("hide") => DoneShown::Hide,
                _ => DoneShown::default(),
            };
        }
        self.expand |= prefs["expandSubtasksByDefault"].as_bool().unwrap_or_default();
    }
}
