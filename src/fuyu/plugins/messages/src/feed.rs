use std::cmp::Reverse;

use crate::book::{Book, Item, Kind, Unread};

const TOGETHER_MS: i64 = 10 * 60_000;
const RECENT_MS: i64 = 15 * 60_000;
pub const DAY_MS: i64 = 86_400_000;

pub struct Thread<'a> {
    pub items: Vec<&'a Item>,
}

impl<'a> Thread<'a> {
    pub fn newest(&self) -> &'a Item {
        self.items[0]
    }

    pub fn id(&self) -> String {
        let oldest = self.items[self.items.len() - 1];
        format!("{}\n{}", oldest.source, oldest.id)
    }

    pub fn is_seen(&self) -> bool {
        self.items.iter().all(|item| item.seen)
    }

    pub fn has(&self, source: &str, id: &str) -> bool {
        self.items
            .iter()
            .any(|item| item.source == source && item.id == id)
    }

    fn takes(&self, item: &Item) -> bool {
        let last = self.items[self.items.len() - 1];
        let words = last.kind == Kind::Words && item.kind == Kind::Words;
        words
            && last.source == item.source
            && last.title == item.title
            && last.at_ms - item.at_ms <= TOGETHER_MS
    }
}

pub fn threads<'a>(book: &'a Book, only: Option<&str>) -> Vec<Thread<'a>> {
    let mut threads: Vec<Thread<'a>> = Vec::new();
    for item in book.newest_first(only) {
        match threads
            .iter_mut()
            .rev()
            .find(|thread| thread.newest().source == item.source)
        {
            Some(thread) if thread.takes(item) => thread.items.push(item),
            _ => threads.push(Thread { items: vec![item] }),
        }
    }
    threads.sort_by_key(|thread| Reverse(thread.newest().at_ms));
    threads
}

pub fn bucket(at_ms: i64, now_ms: i64, offset_ms: i64) -> &'static str {
    let day = |at: i64| (at + offset_ms).div_euclid(DAY_MS);
    if now_ms - at_ms < RECENT_MS {
        return "bucket.recent";
    }
    match day(now_ms) - day(at_ms) {
        ..=0 => "bucket.today",
        1 => "bucket.yesterday",
        _ => "bucket.earlier",
    }
}

pub fn buckets(threads: &[Thread<'_>], now_ms: i64, offset_ms: i64) -> Vec<(&'static str, u32)> {
    let mut buckets: Vec<(&'static str, u32)> = Vec::new();
    for thread in threads {
        let name = bucket(thread.newest().at_ms, now_ms, offset_ms);
        match buckets.last_mut() {
            Some((known, count)) if *known == name => *count += 1,
            _ => buckets.push((name, 1)),
        }
    }
    buckets
}

pub fn count_text(unread: Unread) -> String {
    match unread.count {
        0 => String::new(),
        1..=99 => unread.count.to_string(),
        _ => "99+".to_owned(),
    }
}
