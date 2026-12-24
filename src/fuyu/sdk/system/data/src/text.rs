//! `text/v1`: what is worth doing once in the main program because it needs a large dictionary.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "text/v1";

/// The most texts in one call.
pub const MAX_TEXTS: usize = 500;
/// How many characters of each text are read; the rest is left out.
pub const MAX_CHARS: usize = 4_000;

/// A batch of texts.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Texts {
    /// At most [`MAX_TEXTS`].
    pub texts: Vec<String>,
}

/// The pinyin of the Chinese characters of one text, without tones, `v` for `ü`. Everything that
/// is not a Chinese character is left out, so both are empty for a text without any. A character
/// with several readings gets the one of the word it stands in, as in `yinyue` and `yinhang`, and
/// its common one outside a known word. Words are known in simplified characters. A rare
/// character from the CJK extension blocks may be left out too.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spelling {
    /// Every syllable in full: `zhongwen`.
    pub full: String,
    /// The first letter of every syllable: `zw`.
    pub initials: String,
}

service! {
    /// Text work that needs a large dictionary.
    pub trait Text as TextV1 = "text/v1" {
        /// Spell the Chinese characters of each text, in the order given.
        async fn pinyin(Texts) -> Vec<Spelling>;
    }
}

/// Text work for plugin tests: it records what was asked and answers with what was queued by
/// [`FakeText::answer`]; with nothing queued every spelling is empty.
#[derive(Default)]
pub struct FakeText {
    asked: Mutex<Vec<Texts>>,
    answers: Mutex<VecDeque<Vec<Spelling>>>,
}

impl FakeText {
    /// Queue the answer of the next call.
    pub fn answer(&self, spellings: Vec<Spelling>) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(spellings);
    }

    /// Every call made so far.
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
}
