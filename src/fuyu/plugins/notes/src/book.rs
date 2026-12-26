use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_planner::notes::{Daily, Day};
use serde::{Deserialize, Serialize};

use crate::day::Clock;
use crate::note::{Note, TITLE_CHARS, has_text, image_paths, normalize_title, remove_image, with_line};

pub const MAX_CHARS: usize = 60_000;
pub const IMAGE_FOLDER: &str = "images";
const KEPT_GONE_MS: i64 = 90 * crate::day::DAY_MS;

pub type Shared = Arc<Mutex<Book>>;

pub fn lock(book: &Shared) -> MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Key {
    Note(String),
    Day(String),
    Gone(String),
    Starter,
    Upgraded,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Starter {
    pub date: String,
    pub text: String,
}

#[derive(Default)]
pub struct Book {
    pub notes: Vec<Note>,
    pub frozen: BTreeMap<String, String>,
    pub gone: BTreeMap<String, i64>,
    pub starter: Starter,
    pub clock: Clock,
    pub template: String,
    pub data_dir: String,
    pub db: Option<u64>,
    pub reading: bool,
    pub dirty: BTreeSet<Key>,
    pub told: BTreeSet<String>,
    pub stamp: u64,
    pub imported: bool,
    added: BTreeMap<String, Vec<String>>,
    placed: BTreeMap<String, Vec<String>>,
    seq: u64,
}

impl Book {
    pub fn today(&self, now: i64) -> String {
        self.clock.today(now)
    }

    pub fn find(&self, id: &str) -> Option<&Note> {
        self.notes.iter().find(|note| note.id == id)
    }

    fn find_mut(&mut self, id: &str) -> Option<&mut Note> {
        self.notes.iter_mut().find(|note| note.id == id)
    }

    pub fn daily(&self, date: &str) -> Option<&Note> {
        self.notes
            .iter()
            .filter(|note| note.daily_date.as_deref() == Some(date))
            .min_by(|left, right| left.id.cmp(&right.id))
    }

    pub fn starter_text(&self, date: &str) -> &str {
        if self.starter.date == date { &self.starter.text } else { &self.template }
    }

    pub fn content_for(&self, date: &str) -> String {
        self.daily(date).map_or_else(|| self.starter_text(date).to_owned(), |note| note.content.clone())
    }

    fn written(&self, date: &str, content: &str) -> bool {
        has_text(content, self.starter_text(date)) && has_text(content, &self.template)
            || !image_paths(content).is_empty()
    }

    pub fn has_written(&self, date: &str) -> bool {
        self.daily(date).is_some_and(|note| self.written(date, &note.content))
    }

    pub fn roll(&mut self, now: i64) -> bool {
        let today = self.today(now);
        let over: Vec<(String, String)> = self
            .notes
            .iter()
            .filter_map(|note| note.daily_date.as_deref())
            .filter(|date| *date < today.as_str() && !self.frozen.contains_key(*date))
            .filter_map(|date| {
                let note = self.daily(date)?;
                let content = if self.written(date, &note.content) { note.content.clone() } else { String::new() };
                Some((date.to_owned(), content))
            })
            .collect();
        for (date, content) in over {
            self.told.insert(date.clone());
            self.dirty.insert(Key::Day(date.clone()));
            self.frozen.insert(date, content);
        }
        if self.starter.date == today {
            return false;
        }
        let first = self.starter.date.is_empty();
        self.starter = Starter { date: today.clone(), text: self.template.clone() };
        self.dirty.insert(Key::Starter);
        if !first {
            self.told.insert(today);
        }
        !first
    }

    pub fn day_note(&self, date: &str, now: i64) -> Daily {
        let archived = date < self.today(now).as_str();
        let note = if archived { self.frozen.get(date).cloned().unwrap_or_default() } else { self.content_for(date) };
        Daily::new().with_date(date.to_owned()).with_note(note).with_archived(archived)
    }

    pub fn days_written(&self, from: &str, to: &str, now: i64) -> Vec<Day> {
        let today = self.today(now);
        let within = |date: &str| date >= from && date <= to;
        let mut days: Vec<Day> = self
            .frozen
            .iter()
            .filter(|(date, content)| within(date) && **date < today && !content.is_empty())
            .map(|(date, _)| Day::new().with_date(date.clone()).with_archived(true))
            .collect();
        if within(&today) && self.has_written(&today) {
            days.push(Day::new().with_date(today).with_archived(false));
        }
        days
    }

    pub fn expire_gone(&mut self, now: i64) {
        let old: Vec<String> =
            self.gone.iter().filter(|(_, at)| now - **at > KEPT_GONE_MS).map(|(id, _)| id.clone()).collect();
        for id in old {
            self.gone.remove(&id);
            self.dirty.insert(Key::Gone(id));
        }
    }

    fn free(&self, id: &str) -> bool {
        self.find(id).is_none() && !self.gone.contains_key(id)
    }

    pub fn new_id(&mut self, now: i64) -> String {
        loop {
            self.seq += 1;
            let id = format!("note-{now}-{}", self.seq);
            if self.free(&id) {
                return id;
            }
        }
    }

    pub fn daily_id(&self, date: &str) -> String {
        if let Some(note) = self.daily(date) {
            return note.id.clone();
        }
        let base = format!("daily-{date}");
        let mut id = base.clone();
        let mut number = 1;
        while !self.free(&id) {
            number += 1;
            id = format!("{base}-{number}");
        }
        id
    }

    fn touched(&mut self, id: &str) {
        self.stamp += 1;
        self.dirty.insert(Key::Note(id.to_owned()));
        let Some(date) = self.find(id).and_then(|note| note.daily_date.clone()) else {
            return;
        };
        if date >= self.starter.date && self.frozen.remove(&date).is_some() {
            self.dirty.insert(Key::Day(date.clone()));
        }
        self.told.insert(date);
    }

    fn change(&mut self, id: &str, date: Option<&str>, now: i64, apply: impl FnOnce(&mut Note)) {
        if self.gone.contains_key(id) {
            return;
        }
        if let Some(note) = self.find_mut(id) {
            let before = (note.title.clone(), note.content.clone());
            apply(note);
            if before != (note.title.clone(), note.content.clone()) {
                note.modified_at = now;
                self.touched(id);
            }
            return;
        }
        let start = date.map(|date| self.starter_text(date).to_owned()).unwrap_or_default();
        let mut note = Note {
            id: id.to_owned(),
            content: start.clone(),
            created_at: now,
            modified_at: now,
            daily_date: date.map(str::to_owned),
            ..Note::default()
        };
        apply(&mut note);
        if note.title.is_none() && note.content.trim() == start.trim() {
            return;
        }
        self.notes.push(note);
        self.touched(id);
    }

    pub fn revision(&self, id: &str) -> usize {
        self.added.get(id).map_or(0, Vec::len)
    }

    pub fn edit_body(&mut self, id: &str, date: Option<&str>, seen: usize, typed: &str, now: i64) {
        let mut content: String = typed.chars().take(MAX_CHARS).collect();
        for added in self.added.get(id).map_or(&[][..], |added| added.get(seen..).unwrap_or_default()) {
            if !content.contains(added.as_str()) {
                content = with_line(&content, added);
            }
        }
        if let Some(placed) = self.placed.get_mut(id) {
            placed.retain(|line| {
                let missing = !content.contains(line.as_str());
                if missing {
                    content = with_line(&content, line);
                }
                missing
            });
        }
        self.change(id, date, now, |note| note.content = content);
    }

    pub fn text_of(&self, id: &str, date: Option<&str>) -> String {
        match self.find(id) {
            Some(note) => note.content.clone(),
            None => date.map(|date| self.starter_text(date).to_owned()).unwrap_or_default(),
        }
    }

    pub fn place(&mut self, id: &str, date: Option<&str>, line: &str, now: i64) -> bool {
        let content = with_line(&self.text_of(id, date), line);
        if self.gone.contains_key(id) || content.chars().count() + 2 > MAX_CHARS {
            return false;
        }
        self.change(id, date, now, |note| note.content = content);
        self.placed.entry(id.to_owned()).or_default().push(line.to_owned());
        true
    }

    pub fn closed(&mut self, id: &str) {
        self.placed.remove(id);
    }

    pub fn edit_title(&mut self, id: &str, date: Option<&str>, raw: &str, now: i64) {
        let title: String = raw.chars().take(TITLE_CHARS).collect();
        let title = (!title.trim().is_empty()).then_some(title);
        self.change(id, date, now, |note| note.title = title);
    }

    pub fn replace_today(&mut self, content: &str, now: i64) {
        let today = self.today(now);
        let id = self.daily_id(&today);
        let before = self.content_for(&today);
        if before == content {
            return;
        }
        self.change(&id, Some(&today), now, |note| content.clone_into(&mut note.content));
        self.added.entry(id).or_default().push(content.to_owned());
    }

    pub fn append_today(&mut self, line: &str, now: i64) {
        if line.is_empty() {
            return;
        }
        let today = self.today(now);
        let id = self.daily_id(&today);
        self.change(&id, Some(&today), now, |note| note.content = with_line(&note.content, line));
        self.added.entry(id).or_default().push(line.to_owned());
    }

    pub fn settle(&mut self, id: &str, now: i64) {
        let Some(note) = self.find_mut(id) else {
            return;
        };
        let title = note.title.as_deref().and_then(normalize_title);
        let renamed = title != note.title;
        note.title = title;
        let note = note.clone();
        let start = note.daily_date.as_deref().map_or("", |date| self.starter_text(date));
        if note.title.is_none() && note.content.trim() == start.trim() {
            self.delete(id, now);
        } else if renamed {
            self.touched(id);
        }
    }

    pub fn pin(&mut self, id: &str) {
        if let Some(note) = self.find_mut(id) {
            note.pinned = !note.pinned;
            self.dirty.insert(Key::Note(id.to_owned()));
        }
    }

    pub fn delete(&mut self, id: &str, now: i64) -> Option<Note> {
        let at = self.notes.iter().position(|note| note.id == id)?;
        self.touched(id);
        let note = self.notes.remove(at);
        self.gone.insert(id.to_owned(), now);
        self.dirty.insert(Key::Gone(id.to_owned()));
        Some(note)
    }

    pub fn restore(&mut self, note: Note) {
        let id = note.id.clone();
        if self.gone.remove(&id).is_some() {
            self.dirty.insert(Key::Gone(id.clone()));
        }
        if self.find(&id).is_none() {
            self.notes.push(note);
            self.touched(&id);
        }
    }

    pub fn remove_picture(&mut self, id: &str, path: &str, now: i64) {
        if let Some(note) = self.find(id) {
            let content = remove_image(&note.content, path);
            self.change(id, None, now, |note| note.content = content);
            self.placed.remove(id);
            self.added.entry(id.to_owned()).or_default().push(String::new());
        }
    }

    pub fn image_folder(&self) -> String {
        let root = self.data_dir.replace('\\', "/");
        match root.trim_end_matches('/') {
            "" => IMAGE_FOLDER.to_owned(),
            root => format!("{root}/{IMAGE_FOLDER}"),
        }
    }

    pub fn shown_image(&self, path: &str) -> Option<String> {
        let name = path.strip_prefix(&self.image_folder())?.strip_prefix('/')?;
        Some(format!("data:{IMAGE_FOLDER}/{name}"))
    }

    pub fn unused_images(&self, paths: &[String], held: Option<&Note>) -> Vec<String> {
        let folder = format!("{}/", self.image_folder());
        let used: BTreeSet<String> = self
            .notes
            .iter()
            .chain(held)
            .map(|note| note.content.as_str())
            .chain(self.frozen.values().map(String::as_str))
            .flat_map(image_paths)
            .collect();
        paths
            .iter()
            .filter(|path| path.starts_with(&folder) && !path.contains("..") && !used.contains(*path))
            .cloned()
            .collect()
    }
}
