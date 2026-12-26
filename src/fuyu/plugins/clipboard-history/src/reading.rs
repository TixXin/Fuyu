use std::sync::Arc;

use fuyu_contracts_clipboard::Kind;
use fuyu_plugin::api::Caller;
use fuyu_plugin::{Cx, Failure};
use fuyu_system_image::Source;
use fuyu_system_image::ocr::{Look, Ocr, OcrV1};

use crate::book::{Book, lock};
use crate::item::{HEAD_BYTES, Item, head};
use crate::rules::Secrets;
use crate::secrets::hidden;
use crate::{Act, History};

pub const READ: &str = "ocrText";
const LATEST: usize = 20;

#[derive(Default)]
pub struct Reading {
    busy: bool,
    unable: bool,
    tried: Vec<(String, i64)>,
}

struct Wanted {
    id: String,
    copied_at: i64,
    path: String,
}

fn is_it(item: &Item, id: &str, copied_at: i64) -> bool {
    item.id == id && (item.kind == Kind::Image || item.copied_at == copied_at)
}

pub fn words(item: &Item) -> Option<&str> {
    let words = item.other.get(READ).and_then(serde_json::Value::as_str);
    words.filter(|words| !item.masked && !words.is_empty())
}

fn picture(item: &Item) -> Option<&str> {
    let image = item.image.as_ref().filter(|_| !item.masked && !item.private && !item.lost && !item.missing)?;
    let path = match item.kind {
        Kind::Text => return None,
        Kind::Image => image.original_path.as_str(),
        Kind::Files => item.files.as_deref()?.first()?,
        _ => return None,
    };
    (!path.is_empty() && !item.other.contains_key(READ)).then_some(path)
}

fn next(book: &Book, tried: &[(String, i64)]) -> Option<Wanted> {
    book.items.iter().take(LATEST).find_map(|item| {
        let path = picture(item)?.to_owned();
        let known = tried.iter().any(|(id, copied_at)| is_it(item, id, *copied_at));
        (!known).then(|| Wanted { id: item.id.clone(), copied_at: item.copied_at, path })
    })
}

async fn read(ocr: Arc<dyn Ocr>, path: String) -> Result<String, Failure> {
    let look = Look::new(Source::Path(path)).with_region(None);
    ocr.recognize(Caller::default(), look).await.map(|read| read.text)
}

fn holds_secret(text: &str) -> bool {
    text.lines().any(|line| hidden(line).is_some())
}

impl Book {
    pub fn set_words(&mut self, id: &str, copied_at: i64, text: &str) -> bool {
        let masks = self.rules.secrets != Secrets::Keep && holds_secret(text);
        let Some(item) = self.items.iter_mut().find(|item| is_it(item, id, copied_at)) else {
            return false;
        };
        let kept = if masks { "" } else { head(text.trim(), HEAD_BYTES) };
        item.masked |= masks;
        item.other.insert(READ.to_owned(), kept.into());
        item.spelling = None;
        self.writes.items.insert(id.to_owned());
        true
    }
}

impl History {
    pub(crate) fn read_pictures(&mut self, cx: &mut Cx<Act>) {
        if self.reading.busy || self.reading.unable {
            return;
        }
        let next = {
            let book = lock(&self.book);
            self.reading.tried.retain(|(id, _)| book.find(id).is_some());
            next(&book, &self.reading.tried).filter(|_| book.loaded && book.rules.reads_pictures)
        };
        if let Some(Wanted { id, copied_at, path }) = next {
            self.reading.busy = true;
            cx.run(read(cx.service::<OcrV1>(), path), move |text| Act::Read(id, copied_at, text));
        }
    }

    pub(crate) fn read_again(&mut self, cx: &mut Cx<Act>) {
        self.reading.unable = false;
        self.read_pictures(cx);
    }

    pub(crate) fn read_done(&mut self, id: String, copied_at: i64, text: Result<String, Failure>, cx: &mut Cx<Act>) {
        self.reading.busy = false;
        match text {
            Ok(text) => {
                if lock(&self.book).set_words(&id, copied_at, &text) {
                    self.settle(cx);
                }
            }
            Err(failure) => {
                eprintln!("a picture could not be read: {}", failure.code);
                self.reading.unable = failure.is(Failure::UNSUPPORTED);
                if !self.reading.unable {
                    self.reading.tried.push((id, copied_at));
                }
            }
        }
        self.read_pictures(cx);
    }
}
