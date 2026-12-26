//! The island itself, provided by the main program.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "island/v1";

/// Which page to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Open {
    /// The id of one of your own pages, or `<plugin>/<page>` for a page of another plugin, such as
    /// `@fuyu/todos/main`. Empty is your first page.
    pub page: String,
}

impl Open {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Open { with_page => page: String });

/// Whose settings to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Settings {
    /// The id of a plugin, such as `@fuyu/ai-services`. Empty is yourself.
    pub plugin: String,
}

impl Settings {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Settings { with_plugin => plugin: String });

/// Where a window of yours comes up.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum WindowAt {
    /// Beside the mouse pointer.
    #[default]
    Pointer,
    /// In the middle of the screen the pointer is on.
    Center,
    #[serde(other)]
    Unknown,
}

/// Which of your windows to open.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct OpenWindow {
    /// The id of your `plugin-window/v1` contribution.
    pub window: String,
    /// Where it comes up when it is not open yet. Without it, where your manifest or the user says.
    pub at: Option<WindowAt>,
}

impl OpenWindow {
    pub fn new(window: String) -> Self {
        Self { window, ..Self::default() }
    }
}

fuyu_api::setters!(OpenWindow { with_at => at: Option<WindowAt> });

/// Which of your windows to close.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct CloseWindow {
    /// The id of your `plugin-window/v1` contribution.
    pub window: String,
}

impl CloseWindow {
    pub const fn new(window: String) -> Self {
        Self { window }
    }
}

/// Whether one of your pages is busy.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Hold {
    /// The id of one of your own pages. Empty is your first page.
    pub page: String,
    /// `true` while the page is busy, `false` when it no longer is.
    pub held: bool,
}

impl Hold {
    pub const fn new(page: String, held: bool) -> Self {
        Self { page, held }
    }
}

/// A `fuyu://` link or a file handed to a plugin command that declared `opens_links` or
/// `opens_files`.
///
/// Read it inside `Plugin::command` with `cx.value::<Handed>()`.
///
/// This input comes from a web page or a file sent by somebody else and is **untrusted**. Only
/// show it to the user for review; never run, import, install, or act on it automatically without
/// the user confirming in the UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "handed", rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Handed {
    /// A `fuyu://` link opened from outside Fuyu. Untrusted input: only show it to the user,
    /// never act on it automatically.
    #[non_exhaustive]
    Link {
        /// The `fuyu://` link as opened.
        link: String,
    },
    /// A UTF-8 file opened from outside Fuyu. Only the file name (without any directory path) and
    /// its text (at most 64 KiB) are passed on. Untrusted input: only show it to the user, never
    /// act on it automatically.
    #[non_exhaustive]
    File {
        /// The file name without any directory path.
        name: String,
        /// The UTF-8 contents of the file.
        text: String,
    },
    #[serde(other)]
    Unknown,
}

impl Handed {
    pub fn link(link: String) -> Self {
        Self::Link { link }
    }

    pub fn file(name: String, text: String) -> Self {
        Self::File { name, text }
    }
}

/// Whether something of yours is going on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Stay {
    /// `true` while it goes on, `false` when it no longer does.
    pub on: bool,
}

impl Stay {
    pub const fn new(on: bool) -> Self {
        Self { on }
    }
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
        /// Open a window of your own, or bring it to the front when it is open already. Only when
        /// the user asked for it: fails with `unsupported` otherwise, and with `not-found` when you
        /// have no such window.
        async fn open_window(OpenWindow) -> ();
        /// Close a window of your own. Closing one that is not open does nothing; `not-found` when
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
    windows: Vec<OpenWindow>,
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

    /// The windows asked to be opened, in order.
    pub fn windows_asked(&self) -> Vec<OpenWindow> {
        self.lock().windows.clone()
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

    fn open_window(&self, _caller: Caller, request: OpenWindow) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().windows.push(request);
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

#[cfg(test)]
mod tests {
    use fuyu_api::{decode, encode};

    use super::*;

    #[test]
    fn handed_values_use_the_handed_tag_on_the_wire() {
        let link = Handed::Link { link: "fuyu://action/import?d=abc".into() };
        let link_bytes = encode(&link).unwrap();
        assert_eq!(
            std::str::from_utf8(&link_bytes).unwrap(),
            r#"{"handed":"link","link":"fuyu://action/import?d=abc"}"#
        );
        assert_eq!(decode::<Handed>(&link_bytes).unwrap(), link);

        let file = Handed::File { name: "a.fuyuaction".into(), text: "{}".into() };
        let file_bytes = encode(&file).unwrap();
        assert_eq!(
            std::str::from_utf8(&file_bytes).unwrap(),
            r#"{"handed":"file","name":"a.fuyuaction","text":"{}"}"#
        );
        assert_eq!(decode::<Handed>(&file_bytes).unwrap(), file);
    }
}
