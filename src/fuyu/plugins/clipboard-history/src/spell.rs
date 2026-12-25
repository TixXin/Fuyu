use std::sync::Arc;

use fuyu_system_data::text::{MAX_CHARS, MAX_TEXTS, Spelling, Text, Texts};

use crate::book::{Shared, lock};
use crate::item::Item;

const BATCH_BYTES: usize = 256 * 1024;

pub fn is_letters(word: &str) -> bool {
    !word.is_empty() && word.bytes().all(|byte| byte.is_ascii_lowercase())
}

pub fn needs(typed: &str) -> bool {
    typed.split_whitespace().any(|word| is_letters(&word.to_ascii_lowercase()))
}

pub fn sounds_like(item: &Item, word: &str) -> bool {
    let spelled = item.spelling.as_ref();
    is_letters(word) && spelled.is_some_and(|spelled| spelled.full.contains(word) || spelled.initials.contains(word))
}

fn words(item: &Item) -> String {
    let body = item.text.as_deref().filter(|_| !item.masked).unwrap_or(&item.preview);
    let source = item.source.as_ref().map(|source| source.name.as_str()).unwrap_or_default();
    let read = item.other.get("ocrText").and_then(serde_json::Value::as_str).filter(|_| !item.masked).unwrap_or_default();
    [body, item.note.as_str(), source, read].join(" ").chars().take(MAX_CHARS).collect()
}

fn next(book: &Shared) -> Vec<(String, String)> {
    let mut book = lock(book);
    let (mut batch, mut bytes) = (Vec::new(), 0);
    for item in book.items.iter_mut().filter(|item| item.spelling.is_none()) {
        let words = words(item);
        if words.is_ascii() {
            item.spelling = Some(Spelling::default());
            continue;
        }
        bytes += words.len();
        batch.push((item.id.clone(), words));
        if batch.len() == MAX_TEXTS || bytes >= BATCH_BYTES {
            break;
        }
    }
    batch
}

pub async fn spell(book: Shared, text: Arc<dyn Text>) {
    loop {
        let batch = next(&book);
        if batch.is_empty() {
            return;
        }
        let texts = batch.iter().map(|(_, words)| words.clone()).collect();
        let spelled = match text.pinyin(Default::default(), Texts { texts }).await {
            Ok(spelled) if spelled.len() == batch.len() => spelled,
            Ok(_) => return eprintln!("the pinyin of the history came back in the wrong number"),
            Err(failure) => return eprintln!("the pinyin of the history is missing: {}", failure.code),
        };
        let mut book = lock(&book);
        for ((id, before), spelling) in batch.into_iter().zip(spelled) {
            if let Some(item) = book.items.iter_mut().find(|item| item.id == id && words(item) == before) {
                item.spelling = Some(spelling);
            }
        }
    }
}
