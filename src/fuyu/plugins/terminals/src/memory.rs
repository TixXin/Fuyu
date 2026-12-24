use std::collections::BTreeMap;

use fuyu_plugin::api::Caller;
use fuyu_system_base::Content;
use fuyu_system_data::fs::{Fs, Put, Read, Stat, State};
use serde::{Deserialize, Serialize};

pub const SEEN_FILE: &str = "seen.json";
pub const LOG_FILE: &str = "focus.log";

const KEEP_MS: u64 = 48 * 60 * 60 * 1000;
const MAX_KEPT: usize = 256;
const MAX_LOG: u64 = 64 * 1024;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Seen {
    pub app: String,
    pub seen_at: u64,
}

pub type Book = BTreeMap<String, Seen>;

pub fn prune(book: &mut Book, now: u64) {
    book.retain(|_, seen| now.saturating_sub(seen.seen_at) <= KEEP_MS);
    if book.len() > MAX_KEPT {
        let mut ages: Vec<u64> = book.values().map(|seen| seen.seen_at).collect();
        ages.sort_unstable_by(|a, b| b.cmp(a));
        let cutoff = ages[MAX_KEPT - 1];
        book.retain(|_, seen| seen.seen_at >= cutoff);
    }
}

pub async fn text_of(fs: &dyn Fs, path: &str) -> Option<String> {
    let request = Read { path: path.to_string(), ..Read::default() };
    match fs.read(Caller::default(), request).await.ok()?.content {
        Content::Bytes(bytes) => String::from_utf8(bytes.0).ok(),
        Content::Text(text) => Some(text),
        Content::Blob(_) => None,
    }
}

pub async fn load(fs: &dyn Fs) -> Book {
    text_of(fs, SEEN_FILE).await.and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
}

pub async fn save(fs: &dyn Fs, book: &Book) {
    let Ok(text) = serde_json::to_string(book) else { return };
    let request = Put { path: SEEN_FILE.to_string(), content: Content::Text(text) };
    if let Err(failure) = fs.write(Caller::default(), request).await {
        eprintln!("{failure}");
    }
}

pub struct Attempt {
    head: String,
    steps: Vec<String>,
}

impl Attempt {
    pub fn new(at: u64, agent: &str, session: &str) -> Self {
        let short: String = session.chars().take(8).collect();
        let short = if short.is_empty() { "-".to_string() } else { short };
        Self { head: format!("{at} {agent} {short}"), steps: Vec::new() }
    }

    pub fn note(&mut self, step: impl Into<String>) {
        self.steps.push(step.into());
    }

    pub fn line(&self, outcome: &str) -> String {
        format!("{} | {} | {outcome}\n", self.head, self.steps.join(", "))
    }

    pub async fn finish(self, fs: &dyn Fs, outcome: &str) {
        let path = LOG_FILE.to_string();
        let sizes = fs.stat(Caller::default(), Stat { paths: vec![path.clone()] }).await.unwrap_or_default();
        let full = sizes.first().is_some_and(|status| status.state == State::Present && status.size > MAX_LOG);
        let line = self.line(outcome);
        let done = if full {
            let old = text_of(fs, &path).await.unwrap_or_default();
            let mut half = old.len() / 2;
            while !old.is_char_boundary(half) {
                half += 1;
            }
            let cut = old[half..].find('\n').map_or(old.len(), |at| half + at + 1);
            let content = Content::Text(format!("{}{line}", &old[cut..]));
            fs.write(Caller::default(), Put { path, content }).await
        } else {
            fs.append(Caller::default(), Put { path, content: Content::Text(line) }).await
        };
        if let Err(failure) = done {
            eprintln!("{failure}");
        }
    }
}
