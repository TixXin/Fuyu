use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use fuyu_contracts_search::source::{Change, Item, Items, MAX_ITEMS, STALE, SearchSource, Source};
use fuyu_plugin::api::Caller;
use fuyu_plugin::Failure;

use crate::book::Book;
use crate::note::{Note, sort, summary, without_images};

pub const ME: &str = "@fuyu/notes";
pub const SOURCE: &str = "notes";
pub const ICON: &str = "notebook-pen";

const TITLE_CHARS: usize = 200;
const SUBTITLE_CHARS: usize = 100;
const WORD_CHARS: usize = 64;
const WORDS: usize = 8;

#[derive(Debug, Default)]
pub struct Sent {
    mark: String,
    items: BTreeMap<String, u64>,
}

pub struct Names {
    pub untitled: String,
    pub pictures: String,
}

fn hash(value: impl Hash) -> u64 {
    let mut hasher = DefaultHasher::new();
    value.hash(&mut hasher);
    hasher.finish()
}

fn print(item: &Item) -> u64 {
    hash((&item.title, &item.subtitle, &item.words))
}

fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

fn item(note: &Note, names: &Names) -> Item {
    let summary = summary(&note.content, note.title.as_deref());
    let title = match summary.title.as_str() {
        "" if summary.images > 0 => names.pictures.as_str(),
        "" => names.untitled.as_str(),
        title => title,
    };
    let mut item = Item::new(&note.id, cut(title, TITLE_CHARS));
    let date = note.daily_date.as_deref();
    let subtitle = match date {
        Some(date) if summary.preview.is_empty() => date.to_owned(),
        Some(date) => format!("{date} · {}", summary.preview),
        None => summary.preview.clone(),
    };
    item.subtitle = cut(&subtitle, SUBTITLE_CHARS);
    let body: Vec<char> = without_images(&note.content).split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    item.words = date
        .map(str::to_owned)
        .into_iter()
        .chain(body.chunks(WORD_CHARS).map(|chunk| chunk.iter().collect()))
        .take(WORDS)
        .collect();
    item
}

pub fn items(book: &Book, names: &Names, now: i64) -> Vec<Item> {
    let mut notes: Vec<&Note> = book.notes.iter().collect();
    sort(&mut notes, now);
    notes.into_iter().take(MAX_ITEMS).map(|note| item(note, names)).collect()
}

fn state(items: &[Item]) -> Sent {
    let prints: BTreeMap<String, u64> = items.iter().map(|item| (item.id.clone(), print(item))).collect();
    Sent { mark: format!("{:016x}", hash(&prints)), items: prints }
}

async fn whole(search: &dyn SearchSource, source: Source, items: Vec<Item>, now: Sent) -> Result<Sent, Failure> {
    let held = search.register(Caller::default(), source).await?;
    if held.mark != now.mark {
        let list = Items { source: SOURCE.into(), mark: now.mark.clone(), items };
        search.put(Caller::default(), list).await?;
    }
    Ok(now)
}

pub async fn sync(
    search: Arc<dyn SearchSource>,
    source: Source,
    items: Vec<Item>,
    before: Option<Sent>,
) -> Result<Sent, Failure> {
    let now = state(&items);
    let Some(before) = before.filter(|_| items.len() < MAX_ITEMS) else {
        return whole(&*search, source, items, now).await;
    };
    if before.mark == now.mark {
        return Ok(now);
    }
    let change = Change {
        source: SOURCE.into(),
        was: before.mark,
        mark: now.mark.clone(),
        put: items.iter().filter(|item| before.items.get(&item.id) != now.items.get(&item.id)).cloned().collect(),
        gone: before.items.keys().filter(|id| !now.items.contains_key(*id)).cloned().collect(),
    };
    match search.change(Caller::default(), change).await {
        Ok(_) => Ok(now),
        Err(failure) if failure.code == STALE || failure.code == Failure::NOT_FOUND => {
            whole(&*search, source, items, now).await
        }
        Err(failure) => Err(failure),
    }
}
