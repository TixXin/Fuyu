//! `text/v1`: what is worth doing once in the main program because it needs a large dictionary
//! or parser.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The service name.
pub const SERVICE: &str = "text/v1";

/// The most texts in one call.
pub const MAX_TEXTS: usize = 500;
/// How many characters of each text `pinyin` reads; the rest is left out. `simplify` works on
/// the whole of a text.
pub const MAX_CHARS: usize = 4_000;

/// A batch of texts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Texts {
    /// At most [`MAX_TEXTS`].
    pub texts: Vec<String>,
}

impl Texts {
    pub const fn new(texts: Vec<String>) -> Self {
        Self { texts }
    }
}

/// The pinyin of the Chinese characters of one text, without tones, `v` for `ü`. Everything that
/// is not a Chinese character is left out, so both are empty for a text without any. A character
/// with several readings gets the one of the word it stands in, as in `yinyue` and `yinhang`, and
/// its common one outside a known word. Words are known in simplified characters. A rare
/// character from the CJK extension blocks may be left out too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Spelling {
    /// Every syllable in full: `zhongwen`.
    pub full: String,
    /// The first letter of every syllable: `zw`.
    pub initials: String,
}

impl Spelling {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Spelling { with_full => full: String, with_initials => initials: String });

service! {
    /// Text work that needs a large dictionary or parser.
    pub trait Text as TextV1 = "text/v1" {
        /// Spell the Chinese characters of each text, in the order given.
        async fn pinyin(Texts) -> Vec<Spelling>;
        /// Turn the traditional Chinese characters of each text into simplified ones, one answer
        /// per text, in the order given. An answer has as many characters as its text, so a
        /// position in one holds in the other. Characters are read by the word they stand in:
        /// `乾淨` becomes `干净` and `乾隆` stays. `著` becomes `着` except in words such as
        /// `显著`, and `妳` becomes `你`. What has no simplified form stays as it is, and so does
        /// a whole line that has Japanese kana in it.
        async fn simplify(Texts) -> Vec<String>;
        /// Read one TOML document. A table comes back as an object, a date or time as an object
        /// that holds its text, a number JSON cannot hold as null. `None` for what is not TOML.
        async fn toml(String) -> Option<Value>;
    }
}

/// Text work for plugin tests: it records what was asked and answers with what was queued by
/// [`FakeText::answer`] and [`FakeText::answer_simplify`]; with nothing queued every spelling is
/// empty and every text comes back unchanged. `toml` really reads the document.
#[derive(Default)]
pub struct FakeText {
    asked: Mutex<Vec<Texts>>,
    answers: Mutex<VecDeque<Vec<Spelling>>>,
    asked_to_simplify: Mutex<Vec<Texts>>,
    simplified: Mutex<VecDeque<Vec<String>>>,
}

impl FakeText {
    /// Queue the answer of the next call.
    pub fn answer(&self, spellings: Vec<Spelling>) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(spellings);
    }

    /// Queue the answer of the next `simplify` call.
    pub fn answer_simplify(&self, texts: Vec<String>) {
        self.simplified
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(texts);
    }

    /// Every `simplify` call made so far.
    pub fn asked_to_simplify(&self) -> Vec<Texts> {
        self.asked_to_simplify
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Every `pinyin` call made so far.
    pub fn asked(&self) -> Vec<Texts> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Text for FakeText {
    fn pinyin(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<Spelling>, Failure>> {
        Box::pin(async move {
            let count = request.texts.len();
            self.asked
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = self
                .answers
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            Ok(answer.unwrap_or_else(|| vec![Spelling::default(); count]))
        })
    }

    fn simplify(
        &self,
        _caller: Caller,
        request: Texts,
    ) -> BoxFuture<'_, Result<Vec<String>, Failure>> {
        Box::pin(async move {
            let unchanged = request.texts.clone();
            self.asked_to_simplify
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(request);
            let answer = self
                .simplified
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front();
            Ok(answer.unwrap_or(unchanged))
        })
    }

    fn toml(&self, _caller: Caller, document: String) -> BoxFuture<'_, Result<Option<Value>, Failure>> {
        Box::pin(async move { Ok(::toml::from_str(document.trim_start_matches('\u{feff}')).ok()) })
    }
}
