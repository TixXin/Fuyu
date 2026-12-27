use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use fuyu_contracts_clipboard::{Kind, MAX_IDS, Recorded, Status};

use crate::item::{Image, Item, Source, files_preview, preview};
use crate::reading::READ;
use crate::rules::{Rules, Secrets};
use crate::secrets::hidden;

pub const UNDO_MS: i64 = 10_000;
pub const FORGET_WINDOW_MS: i64 = 2 * 60_000;
const SHORT_REPEAT_MS: i64 = 2_000;
const MAX_NOTE_CHARS: usize = 80;
const MAX_TAGS: usize = 8;
const MAX_TAG_CHARS: usize = 16;

pub type Shared = Arc<Mutex<Book>>;

pub fn lock(book: &Shared) -> MutexGuard<'_, Book> {
    book.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Clone, Debug, PartialEq)]
pub enum Incoming {
    Text { hash: String, text: String, html: Option<String>, truncated: bool, bytes: u64 },
    Image { hash: String, image: Image },
    Files { hash: String, paths: Vec<String> },
}

#[derive(Debug, Default)]
pub struct Writes {
    pub items: BTreeSet<String>,
    pub gone: BTreeSet<String>,
    pub side: BTreeMap<String, (Option<String>, Option<String>)>,
    pub side_gone: BTreeSet<String>,
    pub files: Vec<String>,
    pub pause: bool,
    pub upgraded: bool,
    pub room: Option<(usize, usize)>,
}

impl Writes {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
            && self.gone.is_empty()
            && self.side.is_empty()
            && self.side_gone.is_empty()
            && self.files.is_empty()
            && !self.pause
            && !self.upgraded
            && self.room.is_none()
    }
}

#[derive(Debug, Default)]
pub struct Book {
    pub items: Vec<Item>,
    pub rules: Rules,
    pub offset_ms: i64,
    pub data_dir: String,
    pub db: Option<u64>,
    pub loaded: bool,
    pub imported: bool,
    pub room: Option<(usize, usize)>,
    pub paused_until: Option<i64>,
    pub last_hash: Option<String>,
    pub undo: Option<(i64, Vec<Item>)>,
    pub writes: Writes,
    pub writing: usize,
    pub piecing: bool,
}

fn item_files(item: &Item) -> impl Iterator<Item = &String> {
    item.image
        .iter()
        .flat_map(|image| [&image.original_path, &image.thumbnail_path])
        .filter(|path| !path.is_empty() && !path.starts_with('/') && !path.contains(':'))
}

fn note_and_tags(written: &str) -> (String, Vec<String>) {
    let mut note = Vec::new();
    let mut tags: Vec<String> = Vec::new();
    for word in written.split_whitespace() {
        match word.strip_prefix(['#', '＃']).filter(|tag| !tag.is_empty()) {
            Some(tag) => {
                let tag: String = tag.chars().take(MAX_TAG_CHARS).collect();
                if tags.len() < MAX_TAGS && !tags.iter().any(|known| known.to_lowercase() == tag.to_lowercase()) {
                    tags.push(tag);
                }
            }
            None => note.push(word),
        }
    }
    (note.join(" ").chars().take(MAX_NOTE_CHARS).collect(), tags)
}

impl Book {
    pub fn saved(&self) -> bool {
        self.writes.is_empty() && self.writing == 0
    }

    pub fn paused(&self, now: i64) -> bool {
        self.paused_until.is_some_and(|until| now < until)
    }

    pub fn pause(&mut self, minutes: Option<u32>, now: i64) {
        let until = minutes.map_or(i64::MAX, |minutes| now + i64::from(minutes.clamp(1, 1440)) * 60_000);
        self.paused_until = Some(until);
        self.writes.pause = true;
    }

    pub fn resume(&mut self) {
        self.paused_until = None;
        self.writes.pause = true;
    }

    pub fn status(&self, now: i64) -> Status {
        let paused = self.paused(now);
        Status::new()
            .with_enabled(self.rules.enabled)
            .with_paused(paused)
            .with_paused_until_ms(self.paused_until.filter(|until| paused && *until != i64::MAX))
            .with_count(u32::try_from(self.items.len()).unwrap_or(u32::MAX))
            .with_favorites(u32::try_from(self.items.iter().filter(|item| item.favorite).count()).unwrap_or(u32::MAX))
    }

    pub fn find(&self, id: &str) -> Option<&Item> {
        self.items.iter().find(|item| item.id == id)
    }

    fn touch(&mut self, id: &str) {
        self.writes.items.insert(id.to_owned());
        self.writes.gone.remove(id);
        self.writes.side_gone.remove(id);
    }

    fn drop_for_good(&mut self, item: &Item) {
        self.writes.items.remove(&item.id);
        self.writes.side.remove(&item.id);
        self.writes.gone.insert(item.id.clone());
        self.writes.side_gone.insert(item.id.clone());
        self.forget_files(item);
    }

    fn forget_files(&mut self, item: &Item) {
        let held = |path: &String| {
            let undone = self.undo.iter().flat_map(|(_, items)| items);
            self.items.iter().chain(undone).any(|other| other.id != item.id && item_files(other).any(|used| used == path))
        };
        let free: Vec<String> = item_files(item).filter(|path| !held(path)).cloned().collect();
        self.writes.files.extend(free);
    }

    fn remove_where(&mut self, mut unwanted: impl FnMut(usize, &Item) -> bool) -> u32 {
        let mut place = 0;
        let (gone, kept): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items).into_iter().partition(|item| {
            let out = unwanted(place, item);
            place += 1;
            out
        });
        self.items = kept;
        for item in &gone {
            if self.last_hash.as_deref() == Some(item.hash.as_str()) {
                self.last_hash = None;
            }
            self.drop_for_good(item);
        }
        u32::try_from(gone.len()).unwrap_or(u32::MAX)
    }

    pub fn expire(&mut self, now: i64) -> u32 {
        let days = i64::from(self.rules.retention_days);
        let minutes = i64::from(self.rules.secret_expiry_minutes);
        let expired = self.remove_where(|_, item| {
            if item.favorite {
                return false;
            }
            let age = now - item.copied_at;
            let old = days > 0 && age > days * 86_400_000;
            let secret = item.private || (item.masked && item.kind == Kind::Text);
            old || (minutes > 0 && secret && age >= minutes * 60_000)
        });
        let max = match self.room {
            Some((set, keep)) if set == self.rules.max_items => keep.max(set),
            _ => self.rules.max_items,
        };
        let mut others = 0;
        let over = self.remove_where(|_, item| {
            if item.favorite {
                return false;
            }
            others += 1;
            others > max
        });
        expired + over
    }

    pub fn next_expiry(&self) -> Option<i64> {
        let days = i64::from(self.rules.retention_days);
        let minutes = i64::from(self.rules.secret_expiry_minutes);
        self.items
            .iter()
            .filter(|item| !item.favorite)
            .flat_map(|item| {
                let old = (days > 0).then(|| item.copied_at + days * 86_400_000 + 1);
                let secret = item.private || (item.masked && item.kind == Kind::Text);
                let soon = (minutes > 0 && secret).then(|| item.copied_at + minutes * 60_000);
                old.into_iter().chain(soon)
            })
            .min()
    }

    fn new_id(&self, now: i64, hash: &str) -> String {
        let base = format!("{now}-{}", &hash[..hash.len().min(12)]);
        let mut id = base.clone();
        let mut number = 1;
        while self.find(&id).is_some() {
            number += 1;
            id = format!("{base}-{number}");
        }
        id
    }

    pub fn record(&mut self, incoming: Incoming, source: Option<Source>, from_elsewhere: bool, now: i64) -> Option<Recorded> {
        let (hash, secret) = match &incoming {
            Incoming::Text { hash, text, .. } => (hash.clone(), hidden(text)),
            Incoming::Image { hash, .. } | Incoming::Files { hash, .. } => (hash.clone(), None),
        };
        if secret.is_some() && self.rules.secrets == Secrets::Skip {
            return None;
        }
        if self.last_hash.as_deref() == Some(hash.as_str()) {
            return None;
        }
        self.last_hash = Some(hash.clone());
        let repeated = |first: &Item| first.hash == hash && now - first.copied_at <= SHORT_REPEAT_MS;
        if self.items.first().is_some_and(repeated) {
            return None;
        }
        let bytes = match &incoming {
            Incoming::Text { bytes, .. } => *bytes,
            Incoming::Image { image, .. } => image.byte_size,
            Incoming::Files { .. } => 0,
        };
        let item = match self.items.iter().position(|item| item.hash == hash) {
            Some(at) => {
                let mut item = self.items.remove(at);
                item.copied_at = now;
                item.from_sync = false;
                match incoming {
                    Incoming::Image { image, .. } => item.image = Some(image),
                    Incoming::Files { .. } => {
                        self.writes.files.extend(item.image.take().map(|image| image.thumbnail_path));
                        if !item.masked {
                            item.other.remove(READ);
                        }
                    }
                    Incoming::Text { .. } => {}
                }
                item
            }
            None => {
                let mut item = Item {
                    id: self.new_id(now, &hash),
                    hash,
                    created_at: now,
                    copied_at: now,
                    source,
                    from_sync: from_elsewhere,
                    ..Item::default()
                };
                match incoming {
                    Incoming::Text { text, html, truncated, .. } => {
                        let shown = secret.filter(|_| self.rules.secrets == Secrets::Mask);
                        item.masked = shown.is_some();
                        item.preview = preview(shown.as_deref().unwrap_or(&text));
                        item.truncated = truncated;
                        item.html = if item.masked { None } else { html };
                        item.text = Some(text);
                    }
                    Incoming::Image { image, .. } => {
                        item.kind = Kind::Image;
                        item.preview = format!("{} x {}", image.width, image.height);
                        item.image = Some(image);
                    }
                    Incoming::Files { paths, .. } => {
                        item.kind = Kind::Files;
                        item.preview = files_preview(&paths);
                        item.files = Some(paths);
                    }
                }
                if let Some(side) = item.park() {
                    self.writes.side.insert(item.id.clone(), side);
                }
                item
            }
        };
        let recorded = Recorded::new()
            .with_id(item.id.clone())
            .with_kind(item.kind)
            .with_copied_at(now)
            .with_bytes(bytes)
            .with_files(item.files.as_ref().map_or(0, |files| u32::try_from(files.len()).unwrap_or(u32::MAX)))
            .with_masked(item.masked)
            .with_source(item.source.as_ref().map(|source| source.name.clone()));
        self.touch(&item.id);
        self.items.insert(0, item);
        self.expire(now);
        Some(recorded)
    }

    pub fn show_file(&mut self, id: &str, copied_at: i64, image: Image) {
        let there = |item: &&mut Item| item.id == id && item.copied_at == copied_at && item.kind == Kind::Files;
        match self.items.iter_mut().find(there) {
            Some(item) => {
                item.image = Some(image);
                self.touch(id);
            }
            None => self.writes.files.push(image.thumbnail_path),
        }
    }

    pub fn note_copied(&mut self, id: &str, now: i64) {
        let Some(at) = self.items.iter().position(|item| item.id == id) else {
            return;
        };
        let mut item = self.items.remove(at);
        item.copied_at = now;
        item.from_sync = false;
        self.last_hash = Some(item.hash.clone());
        self.items.insert(0, item);
        self.touch(id);
    }

    pub fn set_favorite(&mut self, ids: &[String], favorite: bool) -> u32 {
        let mut changed = Vec::new();
        for id in ids.iter().take(MAX_IDS) {
            if let Some(item) = self.items.iter_mut().find(|item| item.id == *id && item.favorite != favorite) {
                item.favorite = favorite;
                if !favorite {
                    item.pin_order = None;
                }
                changed.push(id.clone());
            }
        }
        for id in &changed {
            self.touch(id);
        }
        u32::try_from(changed.len()).unwrap_or(u32::MAX)
    }

    pub fn remove(&mut self, ids: &[String], now: i64) -> u32 {
        let wanted: BTreeSet<&String> = ids.iter().take(MAX_IDS).collect();
        let (gone, kept): (Vec<Item>, Vec<Item>) = std::mem::take(&mut self.items)
            .into_iter()
            .partition(|item| !item.favorite && wanted.contains(&item.id));
        self.items = kept;
        if gone.is_empty() {
            return 0;
        }
        self.settle_undo(i64::MAX);
        for item in &gone {
            if self.last_hash.as_deref() == Some(item.hash.as_str()) {
                self.last_hash = None;
            }
            self.writes.items.remove(&item.id);
            self.writes.gone.insert(item.id.clone());
        }
        let count = u32::try_from(gone.len()).unwrap_or(u32::MAX);
        self.undo = Some((now.saturating_add(UNDO_MS), gone));
        count
    }

    pub fn restore(&mut self, now: i64) -> u32 {
        let Some((deadline, items)) = self.undo.take() else {
            return 0;
        };
        if now > deadline {
            self.undo = Some((deadline, items));
            self.settle_undo(now);
            return 0;
        }
        let count = u32::try_from(items.len()).unwrap_or(u32::MAX);
        for item in items {
            if self.items.iter().any(|known| known.id == item.id || known.hash == item.hash) {
                self.writes.side_gone.insert(item.id.clone());
                continue;
            }
            self.touch(&item.id);
            let at = self.items.partition_point(|known| known.copied_at > item.copied_at);
            self.items.insert(at, item);
        }
        count
    }

    pub fn settle_undo(&mut self, now: i64) {
        if self.undo.as_ref().is_none_or(|(deadline, _)| now <= *deadline) {
            return;
        }
        let Some((_, items)) = self.undo.take() else {
            return;
        };
        for item in &items {
            if self.find(&item.id).is_none() {
                self.writes.side.remove(&item.id);
                self.writes.side_gone.insert(item.id.clone());
                self.forget_files(item);
            }
        }
    }

    pub fn clear(&mut self) -> u32 {
        self.settle_undo(i64::MAX);
        self.last_hash = None;
        self.remove_where(|_, item| !item.favorite)
    }

    pub fn forget_cleared(&mut self, now: i64) -> bool {
        let Some(first) = self.items.first() else {
            return false;
        };
        let age = now - first.created_at;
        let recent = (0..=FORGET_WINDOW_MS).contains(&age);
        if first.favorite || !recent || self.last_hash.as_deref() != Some(first.hash.as_str()) {
            return false;
        }
        let id = first.id.clone();
        self.remove_where(|_, item| item.id == id) > 0
    }

    pub fn set_note(&mut self, id: &str, written: &str) -> bool {
        let (note, tags) = note_and_tags(written);
        let Some(item) = self.items.iter_mut().find(|item| item.id == id) else {
            return false;
        };
        item.note = note;
        item.tags = tags;
        item.spelling = None;
        self.touch(id);
        true
    }

    pub fn edit(&mut self, id: &str, text: &str, hash: String, now: i64) -> bool {
        let secrets = self.rules.secrets;
        let limit = self.rules.text_bytes();
        let Some(item) = self.items.iter_mut().find(|item| item.id == id && item.kind == Kind::Text) else {
            return false;
        };
        if item.hash == hash {
            return true;
        }
        let kept = crate::item::head(text, limit);
        item.truncated = kept.len() < text.len();
        let shown = hidden(kept).filter(|_| secrets != Secrets::Keep);
        item.masked = shown.is_some();
        item.preview = preview(shown.as_deref().unwrap_or(kept));
        item.hash = hash;
        item.html = None;
        item.text = Some(kept.to_owned());
        item.edited_at = Some(now);
        item.spelling = None;
        let had_side = std::mem::take(&mut item.long);
        match item.park() {
            Some(side) => {
                self.writes.side.insert(id.to_owned(), side);
                self.touch(id);
            }
            None => {
                self.writes.side.remove(id);
                self.touch(id);
                if had_side {
                    self.writes.side_gone.insert(id.to_owned());
                }
            }
        }
        true
    }

    pub fn load(&mut self, stored: Vec<Item>, paused_until: Option<i64>) {
        if !self.writes.pause {
            self.paused_until = paused_until;
        }
        let mut ids: BTreeMap<String, usize> = BTreeMap::new();
        let mut hashes: BTreeMap<String, usize> = BTreeMap::new();
        for (at, item) in self.items.iter().enumerate() {
            ids.entry(item.id.clone()).or_insert(at);
            hashes.entry(item.hash.clone()).or_insert(at);
        }
        for mut item in stored {
            if item.private && !item.favorite {
                self.drop_for_good(&item);
                continue;
            }
            let known = ids.get(&item.id).into_iter().chain(hashes.get(&item.hash)).min();
            if let Some(known) = known.and_then(|at| self.items.get_mut(*at)) {
                known.favorite |= item.favorite;
                known.pin_order = known.pin_order.or(item.pin_order);
                known.created_at = known.created_at.min(item.created_at);
                if known.note.is_empty() && known.tags.is_empty() {
                    known.note = item.note;
                    known.tags = item.tags;
                }
                let kept = known.id.clone();
                if kept != item.id {
                    self.writes.gone.insert(item.id.clone());
                    self.writes.side_gone.insert(item.id);
                }
                self.writes.items.insert(kept);
                continue;
            }
            if !item.long
                && let Some(side) = item.park()
            {
                self.writes.side.insert(item.id.clone(), side);
                self.writes.items.insert(item.id.clone());
            }
            ids.entry(item.id.clone()).or_insert(self.items.len());
            hashes.entry(item.hash.clone()).or_insert(self.items.len());
            self.items.push(item);
        }
        self.items.sort_by_key(|item| std::cmp::Reverse(item.copied_at));
        self.loaded = true;
    }
}
