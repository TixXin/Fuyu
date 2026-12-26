use std::collections::BTreeMap;

use crate::source::Flash;

const QUIET_MS: i64 = 10_000;
pub const TOGETHER_MS: i64 = 2_000;

#[derive(Default)]
pub struct Flashes {
    last: BTreeMap<String, i64>,
    words: BTreeMap<String, i64>,
}

impl Flashes {
    pub fn words_came(&mut self, source: &str, now_ms: i64) {
        self.words.insert(source.to_owned(), now_ms);
    }

    pub fn is_news(&mut self, source: &str, how: Flash, hint_there: bool, now_ms: i64) -> bool {
        let before = self.last.insert(source.to_owned(), now_ms);
        let within =
            |at: Option<i64>, span: i64| at.is_some_and(|at| now_ms.saturating_sub(at) < span);
        if within(self.words.get(source).copied(), TOGETHER_MS) {
            return false;
        }
        match how {
            Flash::Never => false,
            Flash::Once => !hint_there,
            Flash::AfterQuiet => !within(before, QUIET_MS),
        }
    }

    pub fn forget(&mut self, source: &str) {
        self.last.remove(source);
        self.words.remove(source);
    }

    pub fn keep_sources(&mut self, keep: impl Fn(&str) -> bool) {
        self.last.retain(|source, _| keep(source));
        self.words.retain(|source, _| keep(source));
    }
}
