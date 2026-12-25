use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_base::pieces::{Text, fields, items};
use fuyu_system_base::timer::{Pace, Timer, TimerV1};
use fuyu_system_base::{Bytes, Content};
use fuyu_system_data::fs::{At, Contents, Fs, FsV1, Put, Read};
use fuyu_system_legacy::{Legacy, LegacyV1, Wanted};
use serde_json::{Map, Value};

use crate::book::{Book, IMAGE_FOLDER, Key, lock};
use crate::day::{DAY_MS, days_of};
use crate::note::{Note, TEMPLATE_CHARS, has_text, image_paths, normalize_title};
use crate::{Act, Notes};

const FILES: [&str; 2] = ["todos.json", "todos.json.bak"];
const PIECE: u64 = 1 << 20;
const PREFS: &str = "fuyu-todo-prefs";
const SEEDED: &str = "fuyu-notes-seeded-v1";
const START_HOURS: [u64; 6] = [0, 2, 3, 4, 5, 6];

pub type Keys = BTreeMap<String, String>;

#[derive(Debug, Default)]
pub struct Old {
    pub notes: Vec<Note>,
    pub days: BTreeMap<String, String>,
    pub carried: BTreeMap<String, Value>,
}

fn unreadable() -> Failure {
    Failure::new(Failure::BAD_PARAMS, "the old file cannot be understood")
}

type Parts<'a> = Vec<(String, &'a str)>;

fn part<'a>(parts: &Parts<'a>, name: &str) -> Option<&'a str> {
    parts.iter().rfind(|(known, _)| known == name).map(|(_, value)| *value)
}

fn read_part(parts: &Parts<'_>, name: &str) -> Value {
    part(parts, name).and_then(|value| serde_json::from_str(value).ok()).unwrap_or_default()
}

async fn list<'a>(file: &Parts<'a>, name: &str, pace: &mut Pace) -> Option<Vec<&'a str>> {
    match part(file, name) {
        None => Some(Vec::new()),
        Some(value) => items(value, pace).await,
    }
}

fn words(value: &Value) -> Option<&str> {
    match value {
        Value::Null => Some(""),
        value => value.as_str(),
    }
}

fn millis(value: &Value) -> Option<i64> {
    value.as_f64().map(|number| number as i64).filter(|number| *number > 0)
}

fn noon(date: &str) -> i64 {
    days_of(date).map_or(0, |days| days * DAY_MS + DAY_MS / 2)
}

fn written_note(value: &Value, place: usize, fallback: i64) -> Option<Note> {
    let mut extra: Map<String, Value> = value.as_object()?.clone();
    let mut pull = |key: &str| extra.remove(key).unwrap_or(Value::Null);
    let id = pull("id").as_str().map(str::trim).filter(|id| !id.is_empty()).map(str::to_owned);
    let created_at = millis(&pull("createdAt")).unwrap_or(fallback);
    Some(Note {
        id: id.unwrap_or_else(|| format!("legacy-note-{place}")),
        title: pull("title").as_str().and_then(normalize_title),
        content: words(&pull("content"))?.to_owned(),
        pinned: pull("pinned").as_bool().unwrap_or_default(),
        created_at,
        modified_at: millis(&pull("modifiedAt")).unwrap_or(created_at),
        daily_date: pull("dailyDate").as_str().filter(|date| days_of(date).is_some()).map(str::to_owned),
        extra,
    })
}

fn prefs(keys: &Keys) -> Value {
    keys.get(PREFS).and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default()
}

fn template(keys: &Keys) -> String {
    prefs(keys)["noteTemplate"].as_str().unwrap_or_default().chars().take(TEMPLATE_CHARS).collect()
}

fn choices(keys: &Keys) -> BTreeMap<String, Value> {
    let prefs = prefs(keys);
    let mut choices = BTreeMap::new();
    if prefs["noteTemplate"].is_string() {
        choices.insert("noteTemplate".to_owned(), Value::from(template(keys)));
    }
    if let Some(hour) = prefs["dayStartHour"].as_u64().filter(|hour| START_HOURS.contains(hour)) {
        choices.insert("dayStartHour".to_owned(), Value::from(hour));
    }
    choices
}

pub async fn parse(text: &str, keys: &Keys, timer: Arc<dyn Timer>) -> Option<Old> {
    let mut pace = Pace::new(timer);
    let file = fields(text.trim_start_matches('\u{feff}'), &mut pace).await?;
    if !matches!(part(&file, "version")?, "1" | "2") {
        return None;
    }
    let written: Value = serde_json::from_str(part(&file, "date")?).ok()?;
    let date = written.as_str().filter(|date| date.is_empty() || days_of(date).is_some())?;
    let template = template(keys);
    let daily = read_part(&file, "dailyNote");
    let daily = words(&daily)?;
    let mut old = Old::default();
    let mut seen = BTreeSet::new();
    for (place, raw) in list(&file, "notes", &mut pace).await?.into_iter().enumerate() {
        let note = written_note(&serde_json::from_str(raw).ok()?, place, noon(date))?;
        pace.spend(raw.len()).await;
        if seen.insert(note.id.clone()) {
            old.notes.push(note);
        }
    }
    let mut dropped: BTreeSet<String> = BTreeSet::new();
    for raw in list(&file, "tombstones", &mut pace).await? {
        let stone: Value = serde_json::from_str(raw).ok()?;
        dropped.extend(stone["id"].as_str().map(str::to_owned));
        pace.spend(raw.len()).await;
    }
    let seeding = old.notes.is_empty() && !keys.contains_key(SEEDED);
    let seed = |notes: &mut Vec<Note>, kind: &str, date: &str, content: &str, at: i64| {
        let id = format!("{kind}-{date}");
        let gone = dropped.contains(id.as_str()) || dropped.contains(format!("daily-{date}").as_str());
        if gone || notes.iter().any(|note| note.id == id || note.daily_date.as_deref() == Some(date)) {
            return;
        }
        notes.push(Note {
            id,
            content: content.to_owned(),
            created_at: at,
            modified_at: at,
            daily_date: Some(date.to_owned()),
            ..Note::default()
        });
    };
    if !date.is_empty() && has_text(daily, &template) {
        seed(&mut old.notes, if seeding { "legacy-daily" } else { "daily" }, date, daily, noon(date));
    }
    for raw in items(part(&file, "archives")?, &mut pace).await? {
        let Some(archive) = fields(raw, &mut pace).await else {
            continue;
        };
        let (day, content) = (read_part(&archive, "date"), read_part(&archive, "dailyNote"));
        pace.spend(content.as_str().map_or(0, str::len)).await;
        let Some(day) = day.as_str().filter(|day| days_of(day).is_some()) else {
            continue;
        };
        let content = words(&content)?;
        if !has_text(content, &template) {
            continue;
        }
        old.days.insert(day.to_owned(), content.to_owned());
        if seeding {
            let at = millis(&read_part(&archive, "savedAt")).unwrap_or_else(|| noon(day));
            seed(&mut old.notes, "legacy-archive", day, content, at);
        }
    }
    Some(old)
}

pub fn take(book: &mut Book, old: Old, now: i64) {
    let mut held: BTreeMap<String, usize> = book.notes.iter().enumerate().map(|(at, note)| (note.id.clone(), at)).collect();
    let taken: BTreeSet<String> = book.notes.iter().filter_map(|note| note.daily_date.clone()).collect();
    for mut note in old.notes {
        if book.gone.contains_key(&note.id) {
            continue;
        }
        if let Some(known) = held.get(&note.id).map(|at| &book.notes[*at]) {
            if known.content == note.content && known.title == note.title {
                continue;
            }
            note.id = format!("old-{}", note.id);
            note.daily_date = None;
            if held.contains_key(&note.id) || book.gone.contains_key(&note.id) {
                continue;
            }
        } else if let Some(date) = note.daily_date.as_deref().filter(|date| taken.contains(*date)) {
            if book.daily(date).is_some_and(|held| held.content == note.content) {
                continue;
            }
            note.daily_date = None;
        }
        book.dirty.insert(Key::Note(note.id.clone()));
        if let Some(date) = &note.daily_date {
            book.told.insert(date.clone());
        }
        held.insert(note.id.clone(), book.notes.len());
        book.notes.push(note);
    }
    let today = book.today(now);
    for (date, content) in old.days {
        if date >= today || book.frozen.get(&date).is_some_and(|held| !held.is_empty()) {
            continue;
        }
        book.dirty.insert(Key::Day(date.clone()));
        book.told.insert(date.clone());
        book.frozen.insert(date, content);
    }
    book.imported = true;
    book.dirty.insert(Key::Upgraded);
    book.stamp += 1;
}

async fn read(fs: &dyn Fs, path: &str, offset: u64) -> Result<(Vec<u8>, u64), Failure> {
    let request = Read { path: path.to_owned(), offset, length: Some(PIECE), blob: false };
    match fs.read(Caller::default(), request).await? {
        Contents { content: Content::Bytes(Bytes(bytes)), size } => Ok((bytes, size)),
        _ => Err(unreadable()),
    }
}

async fn file(fs: &dyn Fs, home: &str) -> Result<Option<String>, Failure> {
    let home = home.replace('\\', "/");
    let home = home.trim_end_matches('/');
    if home.is_empty() {
        return Ok(None);
    }
    for name in FILES {
        let path = format!("{home}/{name}");
        let mut text = Text::default();
        loop {
            match read(fs, &path, text.read()).await {
                Ok((more, size)) => {
                    if text.add(&more, size).ok_or_else(unreadable)? {
                        return Ok(Some(text.done()));
                    }
                }
                Err(failure) if failure.code == Failure::NOT_FOUND && text.read() == 0 => break,
                Err(failure) => return Err(failure),
            }
        }
    }
    Ok(None)
}

async fn copy(fs: &dyn Fs, from: &str, to: &str) -> Result<bool, Failure> {
    let Ok((mut piece, size)) = read(fs, from, 0).await else {
        return Ok(false);
    };
    let mut done = 0;
    loop {
        let length = piece.len() as u64;
        let put = Put { path: to.to_owned(), content: Content::Bytes(Bytes(piece)) };
        if done == 0 {
            fs.write(Caller::default(), put).await?;
        } else {
            fs.append(Caller::default(), put).await?;
        }
        done += length;
        if length == 0 || done >= size {
            return Ok(true);
        }
        piece = read(fs, from, done).await?.0;
    }
}

fn whole(path: &str) -> bool {
    path.starts_with('/') || path.starts_with('\\') || path.get(1..2) == Some(":")
}

async fn keep_pictures(fs: &dyn Fs, old: &mut Old, folder: &str, pace: &mut Pace) -> Result<(), Failure> {
    let inside = format!("{folder}/");
    let mut paths = BTreeSet::new();
    for content in old.notes.iter().map(|note| &note.content).chain(old.days.values()) {
        paths.extend(image_paths(content).into_iter().filter(|path| whole(path) && !path.starts_with(&inside)));
        pace.spend(content.len() / 8).await;
    }
    if paths.is_empty() {
        return Ok(());
    }
    fs.create_dir(Caller::default(), At { path: IMAGE_FOLDER.to_owned() }).await?;
    let mut names = BTreeSet::new();
    for path in paths {
        let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let mut name = format!("old-{file}");
        let mut number = 1;
        while names.contains(&name) {
            number += 1;
            name = format!("old-{number}-{file}");
        }
        if !copy(fs, &path.replace('\\', "/"), &format!("{IMAGE_FOLDER}/{name}")).await? {
            continue;
        }
        let (before, after) = (format!("(<{path}>)"), format!("(<{inside}{name}>)"));
        for content in old.notes.iter_mut().map(|note| &mut note.content).chain(old.days.values_mut()) {
            if content.contains(&before) {
                *content = content.replace(&before, &after);
            }
            pace.spend(content.len() / 16).await;
        }
        names.insert(name);
    }
    Ok(())
}

async fn ask(legacy: &dyn Legacy) -> Result<Option<(String, Keys)>, Failure> {
    let Some(home) = legacy.home(Caller::default(), ()).await?.path else {
        return Ok(None);
    };
    let wanted = Wanted { keys: [PREFS, SEEDED].map(str::to_owned).into() };
    let settings = legacy.settings(Caller::default(), wanted).await?;
    Ok(settings.complete.then_some((home, settings.values)))
}

async fn fetch(
    legacy: Arc<dyn Legacy>,
    fs: Arc<dyn Fs>,
    timer: Arc<dyn Timer>,
    folder: String,
) -> Result<Option<Old>, Failure> {
    let asked = ask(&*legacy).await.inspect_err(|failure| eprintln!("the old home was not told: {}", failure.code));
    let Ok(Some((home, keys))) = asked else {
        return Ok(None);
    };
    let Some(text) = file(&*fs, &home).await? else {
        return Ok(None);
    };
    let mut old = parse(&text, &keys, Arc::clone(&timer)).await.ok_or_else(unreadable)?;
    drop(text);
    keep_pictures(&*fs, &mut old, &folder, &mut Pace::new(timer)).await?;
    let mut choices = choices(&keys);
    let written = legacy.adopt_settings(Caller::default(), choices.clone()).await;
    let Ok(written) = written.inspect_err(|failure| eprintln!("the old settings were not carried over: {}", failure.code)) else {
        return Ok(None);
    };
    choices.retain(|key, _| written.contains(key));
    old.carried = choices;
    Ok(Some(old))
}

impl Notes {
    pub(crate) fn import(&mut self, cx: &mut Cx<Act>) {
        let folder = {
            let book = lock(&self.book);
            if book.imported {
                return;
            }
            book.image_folder()
        };
        let work = fetch(cx.service::<LegacyV1>(), cx.service::<FsV1>(), cx.service::<TimerV1>(), folder);
        cx.run(work, Act::OldRead);
    }

    pub(crate) fn old_read(&mut self, found: Result<Option<Old>, Failure>, cx: &mut Cx<Act>) {
        match found {
            Ok(Some(old)) => {
                let mut book = lock(&self.book);
                if book.db.is_some() && !book.imported {
                    if let Some(text) = old.carried.get("noteTemplate").and_then(Value::as_str) {
                        text.clone_into(&mut book.template);
                    }
                    if let Some(hour) = old.carried.get("dayStartHour").and_then(Value::as_u64) {
                        book.clock.start_hour = u8::try_from(hour).unwrap_or_default();
                    }
                    self.brought = !(old.notes.is_empty() && old.days.is_empty());
                    take(&mut book, old, crate::now(cx));
                }
            }
            Ok(None) => return,
            Err(failure) => {
                eprintln!("the old notes could not be read: {}", failure.code);
                self.old_unread = true;
            }
        }
        self.tick(cx);
        self.settle(cx);
    }

    pub(crate) fn start_afresh(&mut self, cx: &mut Cx<Act>) {
        let settled = {
            let book = lock(&self.book);
            book.dirty.is_empty() && book.told.is_empty()
        };
        let wanted = self.brought && settled && !self.writing && self.removed.is_none();
        if wanted != self.afresh {
            self.afresh = wanted;
            cx.start_afresh(wanted);
        }
    }
}
