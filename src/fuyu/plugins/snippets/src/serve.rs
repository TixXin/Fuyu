use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use fuyu_contracts_clipboard::snippets::{
    Addresses, FULL, Filled, Find, Id, MAX_BOOKMARKS, NewBookmark, NewPhrase, Phrase, Phrases, Snippets as Contract,
};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Failure, Handle};
use fuyu_system_base::blob::{Blob, Id as BlobId, each_piece};
use fuyu_system_data::db::Db;
use fuyu_system_data::fs::Fs;
use fuyu_system_input::clipboard::{Clipboard, Content, Data, Kind, Read, Write};

use crate::Act;
use crate::book::{Book, Refused, Shared, lock};
use crate::phrase::{expand, uses};
use crate::store;

pub const MAX_FILLED: u64 = 2 << 20;

#[derive(Clone)]
pub struct Services {
    pub clipboard: Arc<dyn Clipboard>,
    pub blob: Arc<dyn Blob>,
    pub db: Arc<dyn Db>,
    pub fs: Arc<dyn Fs>,
}

fn too_long() -> Failure {
    Failure::new("too-long", "the filled text would be too long")
}

fn said(failure: Failure) -> Failure {
    if failure.is(Failure::TOO_LARGE) { too_long() } else { failure }
}

async fn borrowed(blob: &dyn Blob, id: u64) -> Result<Vec<u8>, Failure> {
    if blob.size(Caller::default(), BlobId::new(id)).await? > MAX_FILLED {
        return Err(too_long());
    }
    let mut bytes = Vec::new();
    each_piece(blob, id, |piece| bytes.extend_from_slice(piece)).await?;
    Ok(bytes)
}

async fn current_text(services: &Services) -> Result<String, Failure> {
    let request = Read::new().with_kinds(vec![Kind::Text]);
    let current = match services.clipboard.read(Caller::default(), request).await {
        Ok(current) => current,
        Err(failure) if failure.is(Failure::TOO_LARGE) => return Err(too_long()),
        Err(_) => return Ok(String::new()),
    };
    match current.content.text {
        Some(Data::Inline(text)) => Ok(text),
        Some(Data::Blob(id)) => {
            let bytes = borrowed(services.blob.as_ref(), id).await;
            let _ = services.blob.release(Caller::default(), BlobId::new(id)).await;
            Ok(String::from_utf8(bytes?).unwrap_or_default())
        }
        _ => Ok(String::new()),
    }
}

pub async fn filled(book: Shared, services: Services, id: String, local_ms: i64) -> Result<String, Failure> {
    let text = lock(&book).phrases.iter().find(|phrase| phrase.id == id).map(|phrase| phrase.text.clone());
    let text = text.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such text"))?;
    let times = uses(&text) as u64;
    let clipboard = if times > 0 { current_text(&services).await? } else { String::new() };
    if (clipboard.len() as u64).saturating_mul(times) > MAX_FILLED {
        return Err(too_long());
    }
    Ok(expand(&text, local_ms, &clipboard))
}

pub async fn copy(book: Shared, services: Services, id: String, local_ms: i64) -> Result<(), Failure> {
    let text = filled(book, services.clone(), id, local_ms).await?;
    let request = Write::new(Content::text(text)).with_unrecorded(true);
    services.clipboard.write(Caller::default(), request).await.map_err(said)
}

pub struct Server {
    pub book: Shared,
    pub services: Services,
    pub handle: Handle<Act>,
}

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

pub fn refusal(refused: Refused) -> Failure {
    match refused {
        Refused::Blank => Failure::new(Failure::BAD_PARAMS, "a text is needed"),
        Refused::NotLink => Failure::new(Failure::BAD_PARAMS, "this is not a web address"),
        Refused::Full => Failure::new(FULL, "there is no room for more"),
    }
}

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

impl Server {
    fn read<T>(&self, look: impl FnOnce(&Book) -> T) -> Result<T, Failure> {
        let book = lock(&self.book);
        if !book.loaded {
            return Err(Failure::new(Failure::NOT_READY, "the snippets are still being read"));
        }
        Ok(look(&book))
    }

    async fn change<T>(&self, make: impl FnOnce(&mut Book) -> Result<T, Refused>) -> Result<T, Failure> {
        self.read(|_| ())?;
        let made = make(&mut lock(&self.book)).map_err(refusal)?;
        self.handle.post(Act::Touched);
        if let Err(failure) = store::flush(Arc::clone(&self.book), Arc::clone(&self.services.db)).await {
            self.handle.post(Act::Flushed(Err(failure.clone())));
            return Err(failure);
        }
        Ok(made)
    }
}

impl Contract for Server {
    fn phrases(&self, _: Caller, request: Find) -> Answer<'_, Phrases> {
        Box::pin(async move {
            self.read(|book| {
                let held = book.phrases.iter().filter(|phrase| phrase.holds(&request.query));
                let phrases = held
                    .map(|phrase| Phrase::new().with_id(phrase.id.clone()).with_title(phrase.title.clone()).with_preview(phrase.preview()))
                    .collect();
                Phrases::new(phrases)
            })
        })
    }

    fn fill(&self, _: Caller, request: Id) -> Answer<'_, Filled> {
        Box::pin(async move {
            let local = now() + self.read(|book| book.offset_ms)?;
            let text = filled(Arc::clone(&self.book), self.services.clone(), request.id, local).await?;
            Ok(Filled::new(text))
        })
    }

    fn save(&self, _: Caller, request: NewPhrase) -> Answer<'_, Id> {
        Box::pin(async move {
            let id = self.change(|book| book.save_phrase(None, &request.title, &request.text, now())).await?;
            Ok(Id::new(id))
        })
    }

    fn bookmark(&self, _: Caller, request: NewBookmark) -> Answer<'_, bool> {
        Box::pin(async move { self.change(|book| book.bookmark(&request.url, &request.title, now())).await })
    }

    fn bookmarked(&self, _: Caller, request: Addresses) -> Answer<'_, Addresses> {
        Box::pin(async move {
            self.read(|book| {
                let asked = request.urls.into_iter().take(MAX_BOOKMARKS);
                Addresses::new(asked.filter(|url| book.bookmarked(url)).collect())
            })
        })
    }
}
