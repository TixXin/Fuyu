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
#[non_exhaustive]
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

impl Bounds {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }
}

/// One window.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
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

impl Window {
    pub fn new(id: u64, title: String, pid: u32, bounds: Bounds, minimized: bool, maximized: bool) -> Self {
        Self { id, title, pid, bounds, minimized, maximized, app: None }
    }
}

fuyu_api::setters!(Window { with_app => app: Option<App> });

/// The window to bring to the front.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Focus {
    /// [`Window::id`].
    pub id: u64,
}

impl Focus {
    pub const fn new(id: u64) -> Self {
        Self { id }
    }
}

/// Where to put a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Place {
    /// [`Window::id`].
    pub id: u64,
    /// The part of the screen it is to show on, counted as [`Window::bounds`]: the shadow and the
    /// invisible border around it are not part of it.
    pub bounds: Bounds,
}

impl Place {
    pub const fn new(id: u64, bounds: Bounds) -> Self {
        Self { id, bounds }
    }
}

/// What [`Windows::set_state`] makes of a window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum WindowState {
    /// Down to the taskbar or the Dock.
    Minimized,
    /// Filling its screen. Windows only.
    Maximized,
    /// Up again, at its ordinary size.
    Restored,
}

/// The window to minimize, maximize or restore.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetState {
    /// [`Window::id`].
    pub id: u64,
    /// What to make of it.
    pub state: WindowState,
}

impl SetState {
    pub const fn new(id: u64, state: WindowState) -> Self {
        Self { id, state }
    }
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
        /// Move and resize a window, restoring it first when minimized or maximized. It does not
        /// come forward and the order of the windows stays. Answers where it is afterwards, which
        /// differs from what was asked when the program does not let its window have that size.
        /// Fails with `gone` when there is no such window, `protected` when it is one of Fuyu's
        /// own, `bad-params` when the size is not above zero, `os-permission` on macOS without the
        /// Accessibility permission and `failed` when the system or the program refuses, as it
        /// does for a window in a full screen space of macOS.
        async fn place(Place) -> Bounds;
        /// Minimize, maximize or restore a window. Only right after the user clicked or pressed
        /// something ([`Caller::by_user`]); at any other time it fails with `unsupported`. Fails
        /// with `gone` when there is no such window, `protected` when it is one of Fuyu's own,
        /// `os-permission` on macOS without the Accessibility permission and `failed` when the
        /// system or the program refuses, as it does for a window that has no such button.
        /// Maximizing is `unsupported` on macOS.
        async fn set_state(SetState) -> ();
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
    simulate_click: bool,
}

#[derive(Default)]
struct FakeState {
    windows: Vec<Window>,
    covered: Vec<Bounds>,
    places: Vec<Place>,
    states: Vec<SetState>,
    refusal: Option<Failure>,
}

impl FakeWindows {
    /// For simulated hosts that do not fill [`Caller::by_user`]: treats every call as a user
    /// action.
    pub fn for_clicks() -> Self {
        Self { simulate_click: true, ..Self::default() }
    }

    /// The windows that were minimized, maximized or restored so far.
    pub fn states(&self) -> Vec<SetState> {
        self.lock().states.clone()
    }

    /// The open windows from here on, the frontmost first.
    pub fn set_windows(&self, windows: Vec<Window>) {
        self.lock().windows = windows;
    }

    /// The covered screens from here on.
    pub fn set_covered(&self, covered: Vec<Bounds>) {
        self.lock().covered = covered;
    }

    /// The windows that were moved so far, and where to.
    pub fn places(&self) -> Vec<Place> {
        self.lock().places.clone()
    }

    /// What [`Windows::place`] fails with from here on; none lets windows move again.
    pub fn refuse_places(&self, failure: Option<Failure>) {
        self.lock().refusal = failure;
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

    fn place(&self, _caller: Caller, request: Place) -> BoxFuture<'_, Result<Bounds, Failure>> {
        let mut state = self.lock();
        if let Some(refusal) = state.refusal.clone() {
            return answer(Err(refusal));
        }
        let Some(window) = state.windows.iter_mut().find(|one| one.id == request.id) else {
            return answer(Err(Failure::new("gone", "no such window")));
        };
        window.bounds = request.bounds;
        window.minimized = false;
        window.maximized = false;
        state.places.push(request);
        answer(Ok(request.bounds))
    }

    fn set_state(&self, caller: Caller, request: SetState) -> BoxFuture<'_, Result<(), Failure>> {
        if !self.simulate_click && !caller.by_user {
            return answer(Err(Failure::new(Failure::UNSUPPORTED, "a user action is required")));
        }
        let mut state = self.lock();
        let Some(window) = state.windows.iter_mut().find(|one| one.id == request.id) else {
            return answer(Err(Failure::new("gone", "no such window")));
        };
        window.minimized = request.state == WindowState::Minimized;
        window.maximized = request.state == WindowState::Maximized;
        state.states.push(request);
        answer(Ok(()))
    }

    fn covered(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Bounds>, Failure>> {
        answer(Ok(self.lock().covered.clone()))
    }
}
