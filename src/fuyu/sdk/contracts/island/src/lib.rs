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

/// Whose settings to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// The id of a plugin, such as `@fuyu/ai-services`. Empty is yourself.
    pub plugin: String,
}

/// Which of your windows to close.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CloseWindow {
    /// The id of your `plugin-window/v1` contribution.
    pub window: String,
}

/// Whether one of your pages is busy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hold {
    /// The id of one of your own pages. Empty is your first page.
    pub page: String,
    /// `true` while the page is busy, `false` when it no longer is.
    pub held: bool,
}

/// Whether something of yours is going on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stay {
    /// `true` while it goes on, `false` when it no longer does.
    pub on: bool,
}

service! {
    /// Open and fold the island, and the other windows of the main program a plugin may ask for.
    pub trait Island as IslandV1 = "island/v1" {
        /// Open the island at a page, and give it the keyboard when the user asked for this. Fails
        /// with `not-found` when the plugin is off or has no such page.
        async fn open(Open) -> ();
        /// Fold the island.
        async fn close(()) -> ();
        /// Open the settings of the main program at a plugin: your own, or one the user has to set
        /// up before yours can go on. Only when the user asked for it: fails with `unsupported`
        /// otherwise, and with `not-found` when that plugin is off or not there.
        async fn settings(Settings) -> ();
        /// Close a pop-up of your own. Closing one that is not open does nothing; `not-found` when
        /// you have no such window.
        async fn close_window(CloseWindow) -> ();
        /// Say that a page of your own is busy, such as with a text half written: while it shows,
        /// the island does not fold when the pointer leaves or another program is used, and the
        /// user gets a button to fold it. Say `held: false` when the work is done; it also ends
        /// when your plugin stops. `not-found` when you are off or have no such page.
        async fn hold(Hold) -> ();
        /// Say that something of yours is going on, such as a song or a to-do in progress: the
        /// island does not tuck itself away when it is left alone. It does not bring a tucked
        /// island back, and the user can still tuck it. Say `on: false` when it is over; it also
        /// ends when your plugin stops. `not-found` when you are off.
        async fn stay(Stay) -> ();
    }
}

/// An island for plugin tests: it remembers what was asked of it.
#[derive(Default)]
pub struct FakeIsland(Mutex<Asked>);

#[derive(Default)]
struct Asked {
    pages: Vec<Option<String>>,
    settings: Vec<String>,
    closed: Vec<String>,
    held: Vec<Hold>,
    stays: Vec<bool>,
}

impl FakeIsland {
    /// The pages asked for so far, in order; `None` is a request to fold.
    pub fn asked(&self) -> Vec<Option<String>> {
        self.lock().pages.clone()
    }

    /// The plugins whose settings were asked for, in order; empty is the caller itself.
    pub fn settings_asked(&self) -> Vec<String> {
        self.lock().settings.clone()
    }

    /// The windows asked to be closed, in order.
    pub fn closed(&self) -> Vec<String> {
        self.lock().closed.clone()
    }

    /// What was said about busy pages, in order.
    pub fn held(&self) -> Vec<Hold> {
        self.lock().held.clone()
    }

    /// What was said about something going on, in order.
    pub fn stays(&self) -> Vec<bool> {
        self.lock().stays.clone()
    }

    fn lock(&self) -> MutexGuard<'_, Asked> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Island for FakeIsland {
    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().pages.push(Some(request.page));
        Box::pin(std::future::ready(Ok(())))
    }

    fn close(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().pages.push(None);
        Box::pin(std::future::ready(Ok(())))
    }

    fn settings(&self, _caller: Caller, request: Settings) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().settings.push(request.plugin);
        Box::pin(std::future::ready(Ok(())))
    }

    fn close_window(&self, _caller: Caller, request: CloseWindow) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().closed.push(request.window);
        Box::pin(std::future::ready(Ok(())))
    }

    fn hold(&self, _caller: Caller, request: Hold) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().held.push(request);
        Box::pin(std::future::ready(Ok(())))
    }

    fn stay(&self, _caller: Caller, request: Stay) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().stays.push(request.on);
        Box::pin(std::future::ready(Ok(())))
    }
}
