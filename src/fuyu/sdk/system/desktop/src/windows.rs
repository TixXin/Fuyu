//! `windows/v1`: the windows of other programs, and which screens are covered full screen.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

use crate::apps::App;

/// The service name.
pub const SERVICE: &str = "windows/v1";

/// A rectangle of the desktop, in physical pixels on Windows and in points on macOS. The top left
/// corner of the primary screen is zero.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Bounds {
    /// The left edge; negative left of the primary screen.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

/// One window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Window {
    /// Stays the same while the window exists.
    pub id: u64,
    /// The text of its title bar; empty when it has none or the system does not tell.
    pub title: String,
    /// The program it belongs to; none when that cannot be told.
    pub app: Option<App>,
    /// The process it belongs to.
    pub pid: u32,
    /// The part of the screen it shows on; where it goes back to when it is minimized.
    pub bounds: Bounds,
    /// Whether it is minimized. macOS tells it only with the Accessibility permission.
    pub minimized: bool,
    /// Whether it is maximized. Always false on macOS.
    pub maximized: bool,
}

/// The window to bring to the front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Focus {
    /// [`Window::id`].
    pub id: u64,
}

service! {
    /// The windows of other programs.
    pub trait Windows as WindowsV1 = "windows/v1" {
        /// The ordinary windows that are open, the frontmost first, minimized ones included. On
        /// macOS the windows in sight come first, then those on other desktops and minimized ones,
        /// in no order of use; a window a program keeps without showing it may be among them.
        async fn list(()) -> Vec<Window>;
        /// The window in front; none on the bare desktop or the taskbar.
        async fn front(()) -> Option<Window>;
        /// Bring a window to the front, restoring it when minimized. Fails with `gone` when
        /// there is no such window and `failed` when the system refuses. On macOS without the
        /// Accessibility permission only its program comes forward, which counts as done.
        async fn focus(Focus) -> ();
        /// The bounds of the screens that a program covers full screen. A maximized window does
        /// not count.
        async fn covered(()) -> Vec<Bounds>;
        /// Sent again when another window comes to the front, or its title, its program or
        /// whether it is maximized or minimized changes; not when it only moves.
        state front -> Option<Window>;
        /// Sent again when a screen becomes covered or uncovered.
        state covered -> Vec<Bounds>;
        /// The taskbar button of a window flashes: its program wants to be looked at. At most once
        /// a second for one window. Windows only; the watch ends with `unsupported` on macOS.
        event flashed -> Window;
    }
}

/// A windows service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeWindows {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    windows: Vec<Window>,
    covered: Vec<Bounds>,
}

impl FakeWindows {
    /// The open windows from here on, the frontmost first.
    pub fn set_windows(&self, windows: Vec<Window>) {
        self.lock().windows = windows;
    }

    /// The covered screens from here on.
    pub fn set_covered(&self, covered: Vec<Bounds>) {
        self.lock().covered = covered;
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn answer<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Windows for FakeWindows {
    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Vec<Window>, Failure>> {
        answer(Ok(self.lock().windows.clone()))
    }

    fn front(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Option<Window>, Failure>> {
        answer(Ok(self.lock().windows.first().cloned()))
    }

    fn focus(&self, _caller: Caller, request: Focus) -> BoxFuture<'_, Result<(), Failure>> {
        let mut state = self.lock();
        let found = state.windows.iter().position(|one| one.id == request.id);
        let done = found.map(|at| {
            let mut window = state.windows.remove(at);
            window.minimized = false;
            state.windows.insert(0, window);
        });
        answer(done.ok_or_else(|| Failure::new("gone", "no such window")))
    }

    fn covered(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Bounds>, Failure>> {
        answer(Ok(self.lock().covered.clone()))
    }
}
