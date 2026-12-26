//! `paste/v1`: paste what is on the clipboard into the window the user came from.
//!
//! Write the clipboard first, then call this: the plugin's pop-up is put away, the window that was
//! in front before it gets the focus back and is sent the paste shortcut.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

pub use fuyu_system_desktop::apps::App;

/// The service name.
pub const SERVICE: &str = "paste/v1";

/// How to paste.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Paste {
    /// Whether to press Enter after pasting.
    #[serde(default)]
    pub enter: bool,
}

impl Paste {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Paste { with_enter => enter: bool });

/// What became of a paste. Whatever it is, the clipboard keeps what was written to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Pasted {
    /// The paste shortcut was sent.
    Sent,
    /// The window runs as administrator, so it takes no keys from here.
    Elevated,
    /// The system does not let the main program press keys; on a Mac, Accessibility is missing.
    Unpermitted,
    /// There is no window to paste into, or the user moved to another one meanwhile. Nothing more
    /// was pressed from then on: no paste, or a paste without its Enter.
    NoTarget,
    #[serde(other)]
    Unknown,
}

service! {
    /// Pasting into the program the user was in.
    pub trait Pasting as PasteV1 = "paste/v1" {
        /// Puts the pop-up away and pastes.
        async fn paste(Paste) -> Pasted;
        /// The program a paste would go to: the one in front, or the one under Fuyu's own windows
        /// while a pop-up is open. None when it cannot be told.
        async fn target(()) -> Option<App>;
    }
}

/// A paste service for plugin tests: it remembers what was asked and answers what the test queued,
/// then [`Pasted::Sent`].
#[derive(Default)]
pub struct FakePasting {
    asked: Mutex<Vec<Paste>>,
    answers: Mutex<VecDeque<Pasted>>,
    target: Mutex<Option<App>>,
}

impl FakePasting {
    /// Queues the answer to one request.
    pub fn answer(&self, pasted: Pasted) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(pasted);
    }

    /// Sets the program [`Pasting::target`] answers.
    pub fn aim(&self, app: Option<App>) {
        *self.target.lock().unwrap_or_else(PoisonError::into_inner) = app;
    }

    /// Every paste asked for so far.
    pub fn asked(&self) -> Vec<Paste> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Pasting for FakePasting {
    fn paste(&self, _caller: Caller, request: Paste) -> BoxFuture<'_, Result<Pasted, Failure>> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        let next = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        Box::pin(async move { Ok(next.unwrap_or(Pasted::Sent)) })
    }

    fn target(&self, _caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        let app = self
            .target
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        Box::pin(async move { Ok(app) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_outcome_is_told_apart_on_the_wire() {
        let outcomes = [
            Pasted::Sent,
            Pasted::Elevated,
            Pasted::Unpermitted,
            Pasted::NoTarget,
        ];
        assert_eq!(
            serde_json::to_value(outcomes).unwrap(),
            serde_json::json!(["sent", "elevated", "unpermitted", "no-target"])
        );
        let request: Paste = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(request, Paste { enter: false });
    }
}
