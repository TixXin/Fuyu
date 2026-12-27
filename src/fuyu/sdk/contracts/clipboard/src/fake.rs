use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use crate::{
    Count, CopyEntry, Detail, EditText, Entry, History, Id, Ids, Kind, List, Listing, Only, PAGE, Pause, SetFavorite,
    SetNote, Status,
};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

#[derive(Default)]
struct Held {
    next: u64,
    entries: Vec<(Entry, Option<String>)>,
    removed: Vec<(Entry, Option<String>)>,
    copied: Vec<CopyEntry>,
    paused: bool,
}

/// For tests of plugins that use the history: it keeps what it is given in memory.
#[derive(Default)]
pub struct FakeHistory(Mutex<Held>);

impl FakeHistory {
    /// Record a text as the newest entry and answer its id.
    pub fn add(&self, text: &str) -> String {
        let mut held = self.lock();
        held.next += 1;
        let id = held.next.to_string();
        let entry = Entry {
            id: id.clone(),
            preview: text.to_owned(),
            ..Entry::default()
        };
        held.entries.insert(0, (entry, Some(text.to_owned())));
        id
    }

    /// Record any entry as the newest one.
    pub fn put(&self, entry: Entry, text: Option<String>) {
        self.lock().entries.insert(0, (entry, text));
    }

    /// Every copy asked for so far.
    pub fn copied(&self) -> Vec<CopyEntry> {
        self.lock().copied.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn status_now(&self) -> Status {
        let held = self.lock();
        Status {
            enabled: true,
            paused: held.paused,
            paused_until_ms: None,
            count: count(held.entries.len()),
            favorites: count(held.entries.iter().filter(|(entry, _)| entry.favorite).count()),
        }
    }

    fn change(&self, id: &str, change: impl FnOnce(&mut Entry, &mut Option<String>)) -> Result<Entry, Failure> {
        let mut held = self.lock();
        let found = held.entries.iter_mut().find(|(entry, _)| entry.id == id);
        let (entry, text) = found.ok_or_else(missing)?;
        change(entry, text);
        Ok(entry.clone())
    }
}

fn count(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

fn missing() -> Failure {
    Failure::new(Failure::NOT_FOUND, "no such entry")
}

fn wanted(entry: &Entry, only: Only) -> bool {
    match only {
        Only::All => true,
        Only::Favorites => entry.favorite,
        Only::Images => entry.kind == Kind::Image,
        Only::Files => entry.kind == Kind::Files,
        Only::Links => entry.preview.starts_with("http://") || entry.preview.starts_with("https://"),
        Only::Colors => entry.preview.starts_with('#'),
        Only::Unknown => false,
    }
}

impl History for FakeHistory {
    fn list(&self, _caller: Caller, request: List) -> Answer<'_, Listing> {
        Box::pin(async move {
            let query = request.query.to_lowercase();
            let held = self.lock();
            let found: Vec<&Entry> = held
                .entries
                .iter()
                .map(|(entry, _)| entry)
                .filter(|entry| wanted(entry, request.only))
                .filter(|entry| entry.preview.to_lowercase().contains(&query) || entry.note.to_lowercase().contains(&query))
                .collect();
            let limit = if request.limit == 0 { PAGE } else { request.limit.min(PAGE) };
            Ok(Listing {
                total: count(found.len()),
                entries: found
                    .into_iter()
                    .skip(request.offset as usize)
                    .take(limit as usize)
                    .cloned()
                    .collect(),
            })
        })
    }

    fn get(&self, _caller: Caller, request: Id) -> Answer<'_, Detail> {
        Box::pin(async move {
            let held = self.lock();
            let found = held.entries.iter().find(|(entry, _)| entry.id == request.id);
            let (entry, text) = found.ok_or_else(missing)?;
            Ok(Detail {
                entry: entry.clone(),
                text: text.clone().filter(|_| !entry.masked),
                html: None,
            })
        })
    }

    fn get_part(&self, caller: Caller, request: crate::ReadPart) -> Answer<'_, crate::TextPart> {
        Box::pin(async move {
            let detail = self.get(caller, Id { id: request.id }).await?;
            detail.part(request.html, request.offset)
        })
    }

    fn copy(&self, _caller: Caller, request: CopyEntry) -> Answer<'_, ()> {
        Box::pin(async move {
            self.change(&request.id, |_, _| ())?;
            self.lock().copied.push(request);
            Ok(())
        })
    }

    fn set_favorite(&self, _caller: Caller, request: SetFavorite) -> Answer<'_, Count> {
        Box::pin(async move {
            let changed = request
                .ids
                .iter()
                .filter(|id| self.change(id, |entry, _| entry.favorite = request.favorite).is_ok())
                .count();
            Ok(Count { count: count(changed) })
        })
    }

    fn remove(&self, _caller: Caller, request: Ids) -> Answer<'_, Count> {
        Box::pin(async move {
            let mut held = self.lock();
            let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut held.entries)
                .into_iter()
                .partition(|(entry, _)| !entry.favorite && request.ids.contains(&entry.id));
            let removed = count(gone.len());
            held.entries = kept;
            held.removed = gone;
            Ok(Count { count: removed })
        })
    }

    fn restore(&self, _caller: Caller, _: ()) -> Answer<'_, Count> {
        Box::pin(async move {
            let mut held = self.lock();
            let back = std::mem::take(&mut held.removed);
            let restored = count(back.len());
            held.entries.extend(back);
            held.entries.sort_by_key(|(entry, _)| std::cmp::Reverse(entry.copied_at));
            Ok(Count { count: restored })
        })
    }

    fn set_note(&self, _caller: Caller, request: SetNote) -> Answer<'_, Entry> {
        Box::pin(async move { self.change(&request.id, |entry, _| entry.note = request.note.clone()) })
    }

    fn edit(&self, _caller: Caller, request: EditText) -> Answer<'_, Entry> {
        Box::pin(async move {
            self.change(&request.id, |entry, text| {
                entry.preview.clone_from(&request.text);
                *text = Some(request.text.clone());
            })
        })
    }

    fn clear(&self, _caller: Caller, _: ()) -> Answer<'_, Count> {
        Box::pin(async move {
            let mut held = self.lock();
            let before = held.entries.len();
            held.entries.retain(|(entry, _)| entry.favorite);
            Ok(Count { count: count(before - held.entries.len()) })
        })
    }

    fn pause(&self, _caller: Caller, _request: Pause) -> Answer<'_, Status> {
        Box::pin(async move {
            self.lock().paused = true;
            Ok(self.status_now())
        })
    }

    fn resume(&self, _caller: Caller, _: ()) -> Answer<'_, Status> {
        Box::pin(async move {
            self.lock().paused = false;
            Ok(self.status_now())
        })
    }

    fn status(&self, _caller: Caller, _: ()) -> Answer<'_, Status> {
        Box::pin(async move { Ok(self.status_now()) })
    }
}
