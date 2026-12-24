//! The island itself, provided by the main program.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "island/v1";

/// Which page to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Open {
    /// The id of one of your own pages, or `<plugin>/<page>` for a page of another plugin, such as
    /// `@fuyu/todos/main`. Empty is your first page.
    pub page: String,
}

service! {
    /// Open and fold the island.
    pub trait Island as IslandV1 = "island/v1" {
        /// Open the island at a page, and give it the keyboard when the user asked for this. Fails
        /// with `not-found` when the plugin is off or has no such page.
        async fn open(Open) -> ();
        /// Fold the island.
        async fn close(()) -> ();
    }
}

/// An island for plugin tests: it remembers what was asked of it.
#[derive(Default)]
pub struct FakeIsland(Mutex<Vec<Option<String>>>);

impl FakeIsland {
    /// The pages asked for so far, in order; `None` is a request to fold.
    pub fn asked(&self) -> Vec<Option<String>> {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Option<String>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Island for FakeIsland {
    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().push(Some(request.page));
        Box::pin(std::future::ready(Ok(())))
    }

    fn close(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().push(None);
        Box::pin(std::future::ready(Ok(())))
    }
}
