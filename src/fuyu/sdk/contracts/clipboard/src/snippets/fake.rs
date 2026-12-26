use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Addresses, Filled, Find, Id, NewBookmark, NewPhrase, Phrase, Phrases, Snippets};

type Answer<'a, T> = BoxFuture<'a, Result<T, Failure>>;

#[derive(Default)]
struct Held {
    next: u64,
    phrases: Vec<(Phrase, String)>,
    bookmarks: Vec<String>,
}

/// For tests of plugins that use the snippets: it keeps what it is given in memory, fills in no
/// variables and takes addresses as they are written.
#[derive(Default)]
pub struct FakeSnippets(Mutex<Held>);

impl FakeSnippets {
    /// Keep a text and answer its id.
    pub fn add(&self, title: &str, text: &str) -> String {
        let mut held = self.lock();
        held.next += 1;
        let id = held.next.to_string();
        let phrase = Phrase {
            id: id.clone(),
            title: title.to_owned(),
            preview: text.to_owned(),
        };
        held.phrases.push((phrase, text.to_owned()));
        id
    }

    /// Every bookmarked address, the newest first.
    pub fn bookmarks(&self) -> Vec<String> {
        self.lock().bookmarks.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Snippets for FakeSnippets {
    fn phrases(&self, _: Caller, request: Find) -> Answer<'_, Phrases> {
        Box::pin(async move {
            let needle = request.query.to_lowercase();
            let held = self.lock();
            let phrases = held
                .phrases
                .iter()
                .filter(|(phrase, text)| format!("{}\n{text}", phrase.title).to_lowercase().contains(&needle))
                .map(|(phrase, _)| phrase.clone())
                .collect();
            Ok(Phrases { phrases })
        })
    }

    fn fill(&self, _: Caller, request: Id) -> Answer<'_, Filled> {
        Box::pin(async move {
            let held = self.lock();
            let found = held.phrases.iter().find(|(phrase, _)| phrase.id == request.id);
            let (_, text) = found.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such text"))?;
            Ok(Filled { text: text.clone() })
        })
    }

    fn save(&self, _: Caller, request: NewPhrase) -> Answer<'_, Id> {
        Box::pin(async move {
            if request.text.trim().is_empty() {
                return Err(Failure::new(Failure::BAD_PARAMS, "a text is needed"));
            }
            Ok(Id {
                id: self.add(&request.title, &request.text),
            })
        })
    }

    fn bookmark(&self, _: Caller, request: NewBookmark) -> Answer<'_, bool> {
        Box::pin(async move {
            let mut held = self.lock();
            if held.bookmarks.contains(&request.url) {
                return Ok(false);
            }
            held.bookmarks.insert(0, request.url);
            Ok(true)
        })
    }

    fn bookmarked(&self, _: Caller, request: Addresses) -> Answer<'_, Addresses> {
        Box::pin(async move {
            let held = self.lock();
            let urls = request.urls.into_iter().filter(|url| held.bookmarks.contains(url)).collect();
            Ok(Addresses { urls })
        })
    }
}
