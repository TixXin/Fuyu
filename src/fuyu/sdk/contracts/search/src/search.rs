//! `search/v1`: search everything the user has, provided by the search plugin.
//!
//! To make your own things findable see [`crate::source`].

mod fake;

use fuyu_api::service;
use serde::{Deserialize, Serialize};

pub use crate::source::{Item, MAX_TEXT, Who};
pub use fake::FakeSearch;

/// The service name.
pub const SERVICE: &str = "search/v1";
/// How many results are shown, and answered when [`Query::limit`] is `0`.
pub const SHOWN: u32 = 8;
/// The most results one [`Query`] answers.
pub const MAX_RESULTS: u32 = 50;

/// Open search on the island.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// What to put in the box, at most [`MAX_TEXT`] characters.
    pub text: String,
}

impl Open {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Open { with_text => text: String });

/// A source that can be searched.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listed {
    /// Whose it is.
    pub who: Who,
    /// What it is called, in the user's language.
    pub title: String,
    /// The name of a Lucide icon, or empty.
    pub icon: String,
    /// The word that searches this source only; empty when it has none or another source took it.
    pub keyword: String,
    /// Smaller comes first.
    pub order: i32,
    /// How many items it has handed over.
    pub count: u32,
    /// It is asked for each search.
    pub asks: bool,
    /// Why it had nothing to say the last time it was asked: `timeout`, or what it said.
    pub problem: Option<String>,
}

impl Listed {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Listed {
    with_who => who: Who,
    with_title => title: String,
    with_icon => icon: String,
    with_keyword => keyword: String,
    with_order => order: i32,
    with_count => count: u32,
    with_asks => asks: bool,
    with_problem => problem: Option<String>,
});

/// Search without showing anything.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Query {
    /// What to look for, at most [`MAX_TEXT`] characters. A leading keyword of a source works as
    /// in the box. Empty for what was used recently.
    pub text: String,
    /// Only this source.
    pub only: Option<Who>,
    /// At most this many, up to [`MAX_RESULTS`]; `0` is [`SHOWN`].
    pub limit: u32,
}

impl Query {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Query { with_text => text: String, with_only => only: Option<Who>, with_limit => limit: u32 });

/// Something that was found.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Hit {
    /// Where it is from.
    pub who: Who,
    /// The item.
    pub item: Item,
}

impl Hit {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Hit { with_who => who: Who, with_item => item: Item });

/// Do something with an item, as if the user had picked it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Pick {
    /// Where it is from.
    pub who: Who,
    /// [`Item::id`].
    pub item: String,
    /// [`Item::title`].
    pub title: String,
    /// The id of one of its actions; empty to open it.
    pub action: String,
    /// What was searched for.
    pub text: String,
}

impl Pick {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Pick {
    with_who => who: Who,
    with_item => item: String,
    with_title => title: String,
    with_action => action: String,
    with_text => text: String,
});

/// How a [`Pick`] went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Done {
    /// Something the source wants to tell the user.
    pub message: String,
    /// A page of the source's plugin it wants shown.
    pub page: String,
}

impl Done {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Done { with_message => message: String, with_page => page: String });

service! {
    /// Search everything.
    pub trait Search as SearchV1 = "search/v1" {
        /// Open search on the island.
        async fn open(Open) -> ();
        /// Every source, the first in order first.
        async fn sources(()) -> Vec<Listed>, items;
        /// Search, the best first. Waits for the sources that are asked, a few seconds at most.
        async fn query(Query) -> Vec<Hit>, items;
        /// Do something with an item. Fails with `not-found` when its source is not there,
        /// `timeout` when it does not report within 10 seconds, and `failed` with its words when
        /// it could not do it.
        async fn run(Pick) -> Done;
        /// A source came, went, or changed its list.
        event changed -> ();
    }
}
