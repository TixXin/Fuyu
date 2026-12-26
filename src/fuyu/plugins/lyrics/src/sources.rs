use std::future::poll_fn;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::Poll;

use fuyu_contracts_media::lyrics::Song;
use fuyu_contracts_media::lyrics_source::{ANSWER_SECONDS, Answer, Asked, Format, MAX_BYTES, MAX_SOURCES, Put, Text};
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Failure, Handle};
use fuyu_system_base::timer::{Timer, Wait};
use serde::{Deserialize, Serialize};

use crate::Act;
use crate::find::Wishes;
use crate::format::{lrc, ttml};
use crate::found::Found;
use crate::online::{Outcome, trouble};

const MAX_SILENT: u8 = 3;
const MAX_NAME: usize = 40;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Added {
    pub plugin: String,
    pub id: String,
    pub name: String,
    pub first: bool,
    pub silent: u8,
}

impl Added {
    pub fn full_id(&self) -> String {
        format!("{}/{}", self.plugin, self.id)
    }

    fn is(&self, plugin: &str, id: &str) -> bool {
        self.plugin == plugin && self.id == id
    }
}

struct Question {
    number: u64,
    plugin: String,
    answer: Option<Option<Text>>,
}

#[derive(Default)]
pub struct Book {
    pub added: Vec<Added>,
    pub wishes: Wishes,
    pub names: Vec<(&'static str, String)>,
    questions: Vec<Question>,
    asked: u64,
}

pub type Shared = Arc<Mutex<Book>>;

pub fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn fits(id: &str) -> bool {
    let known = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"._-".contains(&byte);
    (1..=63).contains(&id.len()) && id.bytes().all(known)
}

impl Book {
    pub fn name_of(&self, id: &str) -> Option<&String> {
        self.names.iter().find(|(known, _)| *known == id).map(|(_, name)| name)
    }

    fn question(&mut self, number: u64) -> Option<&mut Question> {
        self.questions.iter_mut().find(|question| question.number == number)
    }

    pub fn put(&mut self, plugin: &str, put: Put) -> Result<(), Failure> {
        let name: String = put.name.trim().chars().take(MAX_NAME).collect();
        if !fits(&put.id) || name.is_empty() {
            return Err(Failure::new(Failure::BAD_PARAMS, "a source needs an id and a name"));
        }
        let added = Added { plugin: plugin.to_owned(), id: put.id, name, first: put.first, silent: 0 };
        if let Some(known) = self.added.iter_mut().find(|known| known.is(plugin, &added.id)) {
            *known = added;
            return Ok(());
        }
        if self.added.len() >= MAX_SOURCES {
            return Err(Failure::new("busy", "too many lyrics sources"));
        }
        self.added.push(added);
        Ok(())
    }

    pub fn remove(&mut self, plugin: &str, id: &str) -> bool {
        let before = self.added.len();
        self.added.retain(|known| !known.is(plugin, id));
        before != self.added.len()
    }

    pub fn answer(&mut self, plugin: &str, answer: Answer) -> Result<(), Failure> {
        let size = answer.found.as_ref().map_or(0, |found| found.text.len() + found.translation.len());
        if size > MAX_BYTES {
            return Err(Failure::new(Failure::BAD_PARAMS, "the lyrics are too long"));
        }
        if let Some(question) = self.question(answer.ask).filter(|question| question.plugin == plugin) {
            question.answer = Some(answer.found);
        }
        Ok(())
    }

    fn heard(&mut self, source: &Added, spoke: bool) -> bool {
        let Some(known) = self.added.iter_mut().find(|known| known.is(&source.plugin, &source.id)) else { return false };
        known.silent = if spoke { 0 } else { known.silent + 1 };
        let gone = known.silent >= MAX_SILENT;
        self.added.retain(|known| known.silent < MAX_SILENT);
        gone
    }
}

struct Left(Shared, u64);

impl Drop for Left {
    fn drop(&mut self) {
        lock(&self.0).questions.retain(|question| question.number != self.1);
    }
}

fn read(text: &Text) -> Option<Found> {
    match text.format {
        Format::Lrc => lrc::read(&text.text, &text.translation),
        Format::Ttml => ttml::read(&text.text),
        _ => None,
    }
}

pub async fn ask(book: &Shared, handle: &Handle<Act>, timer: &dyn Timer, source: &Added, song: &Song) -> Outcome<Option<Found>> {
    let number = {
        let mut book = lock(book);
        book.asked += 1;
        let number = book.asked;
        book.questions.push(Question { number, plugin: source.plugin.clone(), answer: None });
        number
    };
    let _left = Left(Arc::clone(book), number);
    handle.post(Act::Ask(Asked::new().with_plugin(source.plugin.clone()).with_id(source.id.clone()).with_ask(number).with_song(song.clone())));
    let mut over = timer.wait(Caller::default(), Wait::new(u64::from(ANSWER_SECONDS) * 1_000));
    let answer = poll_fn(|context| {
        if let Some(answer) = lock(book).question(number).and_then(|question| question.answer.take()) {
            return Poll::Ready(Some(answer));
        }
        over.as_mut().poll(context).map(|_| None)
    })
    .await;
    let dropped = lock(book).heard(source, answer.is_some());
    if dropped {
        handle.post(Act::SourcesChanged);
    }
    match answer {
        Some(found) => Ok(found.as_ref().and_then(read)),
        None => trouble(format!("{} did not answer", source.full_id())),
    }
}
