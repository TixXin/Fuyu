use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

use fuyu_contracts_search::source::{Change, Item, Items, MAX_ITEMS, STALE, SearchSource, Source};
use fuyu_plugin::api::Caller;
use fuyu_plugin::Failure;
use fuyu_system_base::timer::{Pace, TURN_BYTES, Timer};

use crate::book::{Shared, lock};
use crate::note::{Note, head, sort, summary, without_images};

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
    let body: Vec<char> = without_images(head(&note.content)).split_whitespace().collect::<Vec<_>>().join(" ").chars().collect();
    item.words = date
        .map(str::to_owned)
        .into_iter()
        .chain(body.chunks(WORD_CHARS).map(|chunk| chunk.iter().collect()))
        .take(WORDS)
        .collect();
    item
}

pub struct Shown {
    pub book: Shared,
    pub names: Names,
    pub now: i64,
}

fn length(item: &Item) -> usize {
    item.title.len() + item.subtitle.len() + item.words.iter().map(String::len).sum::<usize>()
}

impl Shown {
    fn order(&self) -> Vec<(usize, String)> {
        let book = lock(&self.book);
        let places: BTreeMap<&str, usize> = book.notes.iter().enumerate().map(|(at, note)| (note.id.as_str(), at)).collect();
        let mut notes: Vec<&Note> = book.notes.iter().collect();
        sort(&mut notes, self.now);
        notes.into_iter().take(MAX_ITEMS).filter_map(|note| Some((*places.get(note.id.as_str())?, note.id.clone()))).collect()
    }

    fn item(&self, at: usize, id: &str) -> Option<(Item, usize)> {
        let book = lock(&self.book);
        let note = book.notes.get(at).filter(|note| note.id == id).or_else(|| book.find(id))?;
        Some((item(note, &self.names), head(&note.content).len()))
    }

    async fn items(&self, pace: &mut Pace) -> (Vec<Item>, Sent) {
        let (mut items, mut prints) = (Vec::new(), BTreeMap::new());
        for (at, id) in self.order() {
            if let Some((item, bytes)) = self.item(at, &id) {
                prints.insert(id, print(&item));
                items.push(item);
                pace.spend(bytes).await;
            }
        }
        let mark = format!("{:016x}", hash(&prints));
        (items, Sent { mark, items: prints })
    }
}

async fn send(
    search: &dyn SearchSource,
    was: Option<String>,
    items: Vec<Item>,
    mut gone: Vec<String>,
    mark: &str,
) -> Result<(), Failure> {
    let mut rest = items.into_iter().peekable();
    let mut was = was;
    for number in 1.. {
        let (mut put, mut bytes) = (Vec::new(), 0);
        while let Some(item) = rest.next_if(|_| bytes < TURN_BYTES) {
            bytes += length(&item);
            put.push(item);
        }
        let last = rest.peek().is_none();
        let mark = if last { mark.to_owned() } else { format!("{mark}/{number}") };
        if let Some(was) = was.replace(mark.clone()) {
            let change = Change::new(SOURCE.into(), was).with_mark(mark).with_put(put).with_gone(std::mem::take(&mut gone));
            search.change(Caller::default(), change).await?;
        } else {
            search.put(Caller::default(), Items::new(SOURCE.into(), put).with_mark(mark)).await?;
        }
        if last {
            break;
        }
    }
    Ok(())
}

async fn whole(search: &dyn SearchSource, source: Source, items: Vec<Item>, now: Sent) -> Result<Sent, Failure> {
    let held = search.register(Caller::default(), source).await?;
    if held.mark != now.mark {
        send(search, None, items, Vec::new(), &now.mark).await?;
    }
    Ok(now)
}

pub async fn sync(
    search: Arc<dyn SearchSource>,
    source: Source,
    shown: Shown,
    before: Option<Sent>,
    timer: Arc<dyn Timer>,
) -> Result<Sent, Failure> {
    let (items, now) = shown.items(&mut Pace::new(timer)).await;
    let Some(before) = before.filter(|_| items.len() < MAX_ITEMS) else {
        return whole(&*search, source, items, now).await;
    };
    if before.mark == now.mark {
        return Ok(now);
    }
    let put = items.iter().filter(|item| before.items.get(&item.id) != now.items.get(&item.id)).cloned().collect();
    let gone = before.items.keys().filter(|id| !now.items.contains_key(*id)).cloned().collect();
    match send(&*search, Some(before.mark), put, gone, &now.mark).await {
        Ok(()) => Ok(now),
        Err(failure) if failure.code == STALE || failure.code == Failure::NOT_FOUND => {
            whole(&*search, source, items, now).await
        }
        Err(failure) => Err(failure),
    }
}
