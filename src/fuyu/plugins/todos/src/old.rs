use std::collections::BTreeMap;
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{Contents, Fs, FsV1, Read};
use fuyu_system_legacy::{Legacy, LegacyV1, Wanted};
use serde_json::{Map, Value};

use crate::book::Book;
use crate::day;
use crate::item::{Color, RepeatKind, Todo, clean_project, priority_from};
use crate::repeat::Marks;
use crate::settings::Rules;
use crate::{Act, DoneShown, Sort, Todos, lock};

const FILES: [&str; 2] = ["todos.json", "todos.json.bak"];
const PIECE: u64 = 1 << 20;
const KEPT_DAYS: [i64; 3] = [90, 180, 365];
const KEYS: [&str; 2] = ["fuyu-settings", "fuyu-todo-prefs"];

pub type Keys = BTreeMap<String, String>;

pub struct Found {
    pub file: String,
    pub keys: Keys,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old file cannot be understood")
}

async fn read(fs: &dyn Fs, home: &str) -> Result<Option<String>, Failure> {
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return Ok(None);
    }
    for name in FILES {
        let path = format!("{home}/{name}");
        let mut bytes = Vec::new();
        loop {
            let request = Read { path: path.clone(), offset: bytes.len() as u64, length: Some(PIECE), blob: false };
            match fs.read(Caller::default(), request).await {
                Ok(Contents { content: Content::Bytes(Bytes(more)), size }) => {
                    let done = more.is_empty() || (bytes.len() + more.len()) as u64 >= size;
                    bytes.extend(more);
                    if done {
                        return String::from_utf8(bytes).map(Some).map_err(|_| unreadable());
                    }
                }
                Ok(_) => return Err(unreadable()),
                Err(failure) if failure.code == Failure::NOT_FOUND && bytes.is_empty() => break,
                Err(failure) => return Err(failure),
            }
        }
    }
    Ok(None)
}

async fn ask(legacy: &dyn Legacy) -> Result<Option<(String, Keys)>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(None);
    };
    let wanted = Wanted { keys: KEYS.map(str::to_owned).into() };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    Ok(settings.complete.then_some((home, settings.values)))
}

async fn fetch(legacy: Arc<dyn Legacy>, fs: Arc<dyn Fs>) -> Result<Option<Found>, Failure> {
    let asked = ask(&*legacy).await.inspect_err(|failure| eprintln!("the old home was not told: {}", failure.code));
    let Ok(Some((home, keys))) = asked else {
        return Ok(None);
    };
    Ok(read(&*fs, &home).await?.map(|file| Found { file, keys }))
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

fn todos(value: &Value) -> Option<Vec<Todo>> {
    value.as_array()?.iter().map(todo).collect()
}

fn origin(value: &Value, date: &str, id: String) -> String {
    match value["entityId"].as_str().filter(|origin| !origin.is_empty()) {
        Some(origin) => origin.to_owned(),
        None => id.strip_suffix(&format!("@{date}")).map(str::to_owned).unwrap_or(id),
    }
}

pub fn parse(text: &str) -> Option<Book> {
    let file: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).ok()?;
    if !matches!(file["version"].as_u64(), Some(1 | 2)) {
        return None;
    }
    let today = file["date"].as_str().filter(|date| date.is_empty() || day::valid(date))?;
    let mut book = Book {
        today: today.to_owned(),
        live: todos(&file["todos"])?,
        later: todos(&file["scheduled"])?,
        ..Book::default()
    };
    if !book.later.iter().all(|todo| todo.planned.as_deref().is_some_and(day::valid)) {
        return None;
    }
    for archive in file["archives"].as_array()? {
        let date = archive["date"].as_str().filter(|date| day::valid(date))?;
        for value in archive["todos"].as_array()? {
            let mut todo = todo(value)?;
            todo.id = origin(value, date, todo.id);
            let record = book.past.entry(date.to_owned()).or_default();
            if record.iter().all(|kept| kept.id != todo.id) {
                record.push(todo);
            }
        }
    }
    Some(book)
}

fn object(keys: &Keys, key: &str) -> Value {
    keys.get(key).and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default()
}

pub fn take(book: &mut Book, mut old: Book, keys: &Keys, marks: &Marks) {
    let prefs = object(keys, "fuyu-todo-prefs");
    let settings = object(keys, "fuyu-settings");
    let rules = Rules {
        carry_over: settings["carryOverIncompleteTodos"].as_bool().unwrap_or(true),
        keep_days: prefs["archiveRetentionDays"]
            .as_i64()
            .filter(|days| KEPT_DAYS.contains(days))
            .and_then(|days| i32::try_from(days).ok())
            .unwrap_or_default(),
        ..Rules::default()
    };
    if !book.today.is_empty() {
        let at = day::wall(&old.today, 0, 0, 0).unwrap_or_default();
        old.roll(&book.today, &rules, marks, at);
    }
    let listed = settings["todoProjects"].as_array().map_or(&[][..], Vec::as_slice);
    for pinned in [true, false] {
        for project in listed {
            if project["pinned"].as_bool().unwrap_or_default() == pinned
                && let Some(name) = project["name"].as_str()
            {
                book.keep_project(name);
            }
        }
    }
    let mut known: Vec<String> = book.gone.keys().cloned().collect();
    for todo in book.live.iter().chain(&book.later).chain(book.past.values().flatten()) {
        known.push(todo.id.clone());
    }
    for (from, later) in [(old.live, false), (old.later, true)] {
        for todo in from.into_iter().filter(|todo| !known.contains(&todo.id)) {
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
        let record = book.past.entry(date).or_default();
        let fresh: Vec<Todo> = todos.into_iter().filter(|todo| record.iter().all(|kept| kept.id != todo.id)).collect();
        record.extend(fresh);
    }
    book.sort_later();
    book.imported = true;
}

impl Todos {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        if lock(&self.core).book.imported {
            return;
        }
        cx.run(fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>()), Act::OldRead);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Found>, Failure>) {
        let old = match found {
            Ok(None) => return,
            Ok(Some(found)) => parse(&found.file).map(|old| (old, found.keys)),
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
