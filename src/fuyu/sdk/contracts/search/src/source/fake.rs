use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Answer, Change, Held, Id, Item, Items, MAX_ITEMS, Ran, STALE, SearchSource, Source};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

struct Kept {
    source: Source,
    mark: String,
    items: Vec<Item>,
}

impl Kept {
    fn held(&self) -> Held {
        Held {
            mark: self.mark.clone(),
            count: u32::try_from(self.items.len()).unwrap_or(u32::MAX),
        }
    }
}

#[derive(Default)]
struct Tables {
    kept: Vec<Kept>,
    answers: Vec<Answer>,
    ran: Vec<Ran>,
}

impl Tables {
    fn find(&mut self, id: &str) -> Result<&mut Kept, Failure> {
        let found = self.kept.iter_mut().find(|kept| kept.source.id == id);
        found.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "register the source first"))
    }
}

/// For tests of plugins that are found by search: it keeps what the plugin gives.
///
/// Ask and run by sending the events:
/// `fake.emit(SearchSourceV1::asked(), &Asked::Look(…))`, then look at [`FakeSources::answers`].
#[derive(Default)]
pub struct FakeSources(Mutex<Tables>);

impl FakeSources {
    fn lock(&self) -> MutexGuard<'_, Tables> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The sources registered now.
    pub fn sources(&self) -> Vec<Source> {
        self.lock().kept.iter().map(|kept| kept.source.clone()).collect()
    }

    /// The list of a source; empty for one that is not there.
    pub fn items(&self, source: &str) -> Vec<Item> {
        self.lock().find(source).map(|kept| kept.items.clone()).unwrap_or_default()
    }

    /// Forget everything, like a search plugin that lost its database. Send `wanted` afterwards.
    pub fn forget(&self) {
        *self.lock() = Tables::default();
    }

    /// Every answer so far.
    pub fn answers(&self) -> Vec<Answer> {
        self.lock().answers.clone()
    }

    /// Every report about a run so far.
    pub fn ran(&self) -> Vec<Ran> {
        self.lock().ran.clone()
    }
}

impl SearchSource for FakeSources {
    fn register(&self, _caller: Caller, source: Source) -> Reply<'_, Held> {
        Box::pin(async move {
            let mut tables = self.lock();
            if let Ok(kept) = tables.find(&source.id) {
                kept.source = source;
                return Ok(kept.held());
            }
            tables.kept.push(Kept { source, mark: String::new(), items: Vec::new() });
            Ok(Held::default())
        })
    }

    fn put(&self, _caller: Caller, request: Items) -> Reply<'_, Held> {
        Box::pin(async move {
            let mut tables = self.lock();
            let kept = tables.find(&request.source)?;
            kept.items = request.items;
            kept.items.truncate(MAX_ITEMS);
            kept.mark = request.mark;
            Ok(kept.held())
        })
    }

    fn change(&self, _caller: Caller, request: Change) -> Reply<'_, Held> {
        Box::pin(async move {
            let mut tables = self.lock();
            let kept = tables.find(&request.source)?;
            if kept.mark != request.was {
                return Err(Failure::new(STALE, "put the whole list"));
            }
            kept.items.retain(|item| !request.gone.contains(&item.id));
            for item in request.put {
                match kept.items.iter_mut().find(|known| known.id == item.id) {
                    Some(known) => *known = item,
                    None => kept.items.push(item),
                }
            }
            kept.items.truncate(MAX_ITEMS);
            kept.mark = request.mark;
            Ok(kept.held())
        })
    }

    fn remove(&self, _caller: Caller, request: Id) -> Reply<'_, bool> {
        Box::pin(async move {
            let mut tables = self.lock();
            let before = tables.kept.len();
            tables.kept.retain(|kept| kept.source.id != request.id);
            Ok(tables.kept.len() != before)
        })
    }

    fn answer(&self, _caller: Caller, request: Answer) -> Reply<'_, bool> {
        Box::pin(async move {
            self.lock().answers.push(request);
            Ok(true)
        })
    }

    fn ran(&self, _caller: Caller, request: Ran) -> Reply<'_, bool> {
        Box::pin(async move {
            self.lock().ran.push(request);
            Ok(true)
        })
    }
}
