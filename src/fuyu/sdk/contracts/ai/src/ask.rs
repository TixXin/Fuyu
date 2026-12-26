//! `ask/v1`: hand text to the quick ask page on the island, provided by the ask plugin.

use fuyu_api::service;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "ask/v1";
/// The most characters of [`Open::text`] that are taken; the rest is left out.
pub const MAX_TEXT: usize = 20_000;

/// Open quick ask on the island.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// What the question is about, at most [`MAX_TEXT`] characters. It is put where the user can
    /// read and change it, or take it away, and is sent only when they send a question. Empty just
    /// opens the page.
    pub text: String,
}

impl Open {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Open { with_text => text: String });

service! {
    /// Quick ask.
    pub trait QuickAsk as AskV1 = "ask/v1" {
        /// Open the page with this text and let the user ask. Nothing is asked by itself.
        async fn open(Open) -> ();
    }
}
