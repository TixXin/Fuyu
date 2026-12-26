//! `translation/v1`: show the user a translation on the island, provided by the translation plugin.
//! To get a translation back without showing anything, use `translator/v1`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "translation/v1";

/// What to show.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Show {
    /// The text. A blank one is `bad-params`; for one longer than
    /// [`MAX_CHARS`](crate::translator::MAX_CHARS) the user is told that it is too long.
    pub text: String,
    /// Its translation, when you already have it. Without it the text is translated the way the
    /// user set in the plugin.
    pub translated: Option<String>,
}

impl Show {
    pub fn new(text: String) -> Self {
        Self { text, ..Self::default() }
    }

    /// 和翻译服务共用的输入检查。
    pub fn validate(&self) -> Result<(), Failure> {
        if self.text.trim().is_empty() {
            return Err(Failure::new(Failure::BAD_PARAMS, "there is no text"));
        }
        Ok(())
    }
}

fuyu_api::setters!(Show { with_translated => translated: Option<String> });

service! {
    /// Translations on the island.
    pub trait Translations as TranslationV1 = "translation/v1" {
        /// Show the translation of a text as one line for eight seconds, from where the user can
        /// take both texts to the translation page. It answers as soon as the text is taken: what
        /// goes wrong later, such as a missing key, is told to the user, not to you. A later text
        /// replaces the one before.
        async fn show(Show) -> ();
    }
}

/// For tests of plugins that show translations: it remembers what was shown.
#[derive(Default)]
pub struct FakeTranslations {
    shown: Mutex<Vec<Show>>,
}

impl FakeTranslations {
    /// Everything shown so far.
    pub fn shown(&self) -> Vec<Show> {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Show>> {
        self.shown.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Translations for FakeTranslations {
    fn show(&self, _caller: Caller, request: Show) -> BoxFuture<'_, Result<(), Failure>> {
        if let Err(failure) = request.validate() {
            return Box::pin(async move { Err(failure) });
        }
        self.lock().push(request);
        Box::pin(async { Ok(()) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::{Context, Poll, Waker};

    #[test]
    fn blank_text_is_refused_without_recording_a_translation() {
        let fake = FakeTranslations::default();
        let request = Show::new(" \t\n".into());
        let mut call = fake.show(Caller::default(), request);
        let result = call.as_mut().poll(&mut Context::from_waker(Waker::noop()));
        assert!(matches!(result, Poll::Ready(Err(error)) if error.is(Failure::BAD_PARAMS)));
        assert!(fake.shown().is_empty());
    }
}
