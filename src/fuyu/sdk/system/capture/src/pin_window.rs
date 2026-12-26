//! `pin-window/v1`: small windows that keep a picture on top of everything else.
//!
//! The main program draws the window and does on its own what has to follow the hand:
//!
//! - The wheel zooms about the pointer, [`ZOOM_STEP`] times per notch, between [`MIN_ZOOM`] and
//!   [`MAX_ZOOM`]; within 0.02 of 1 it becomes 1.
//! - Ctrl (or Command on a Mac) and the wheel change how solid the picture is, a tenth per
//!   notch, between [`MIN_OPACITY`] and 1.
//! - Dragging anywhere on the picture moves it.
//! - A double click (350 ms, 6 logical pixels) folds the picture to a square of
//!   [`FOLDED_SIDE`] logical pixels at its top left corner, and unfolds it again.
//! - A right click opens [`Show::menu`]. The keys of an entry choose it while the window has
//!   the keyboard. A disabled entry does neither.
//! - While folded or being drawn on, the wheel does nothing.
//!
//! What the user did by hand arrives as [`PinEvent::Changed`] once the hand has stopped.
//! A window of which less than 40 logical pixels would show is brought back onto the nearest
//! display, also when displays or their scales change. Only what is on screen is decoded, at the
//! size it is shown.
//!
//! Two limits hold whatever a plugin asks. A picture is never less solid than [`MIN_OPACITY`].
//! An unfolded one is never wider or taller than [`MAX_SCREEN_SHARE`] of the display it is on: a
//! zoom that would make it so is lowered, below [`MIN_ZOOM`] for a picture large enough. The zoom
//! asked for comes back on a display that has room for it. [`Shown`] tells how it stands.
//!
//! The windows stay while the plugin is not running, also over a crash it is started again from.
//! They close when it is turned off, by the user or by the main program after repeated crashes,
//! when it is removed and when the main program quits. A plugin that starts asks
//! [`PinWindows::list`] which of its windows are still up.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

use crate::screen::Point;

/// The service name.
pub const SERVICE: &str = "pin-window/v1";

/// The smallest zoom.
pub const MIN_ZOOM: f32 = 0.1;
/// The largest zoom.
pub const MAX_ZOOM: f32 = 8.0;
/// How much one notch of the wheel zooms.
pub const ZOOM_STEP: f32 = 1.1;
/// The least solid a picture can be.
pub const MIN_OPACITY: f32 = 0.2;
/// The most of its display, along either side, that an unfolded picture takes.
pub const MAX_SCREEN_SHARE: f32 = 0.8;
/// The side of a folded picture in logical pixels; a smaller picture keeps its smaller side.
pub const FOLDED_SIDE: u32 = 56;
/// The most windows one plugin has at a time.
pub const MAX_WINDOWS: usize = 20;

/// One entry of the menu of a window.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct MenuEntry {
    /// Comes back in [`PinEvent::Chosen`].
    pub id: String,
    /// What it says.
    pub label: String,
    /// Keys that choose it, written as for `hotkey/v1`: `Escape`, `Space`, `1`, `Ctrl+C`. `Ctrl`
    /// is Command on a Mac.
    pub keys: Vec<String>,
    /// Shown greyed out.
    pub disabled: bool,
    /// A line is drawn above it.
    pub separated: bool,
}

impl MenuEntry {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(MenuEntry {
    with_id => id: String,
    with_label => label: String,
    with_keys => keys: Vec<String>,
    with_disabled => disabled: bool,
    with_separated => separated: bool,
});

/// Put a picture in a window of its own. An id that is already up is changed to match.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Show {
    /// Your name for the window.
    pub id: String,
    /// The picture: a full path, or one relative to the plugin's data folder.
    pub path: String,
    /// The name read out by screen readers.
    pub name: String,
    /// The top left corner on the virtual desktop (physical pixels on Windows, logical points on
    /// macOS). Without it the window appears by the pointer, inside that display.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
    /// Screen pixels per picture pixel, lowered past [`MAX_SCREEN_SHARE`].
    pub zoom: f32,
    /// From [`MIN_OPACITY`] to 1; less is raised to it.
    pub opacity: f32,
    /// Show it folded.
    #[serde(default)]
    pub folded: bool,
    /// Take the keyboard.
    #[serde(default)]
    pub focus: bool,
    /// The right click menu.
    #[serde(default)]
    pub menu: Vec<MenuEntry>,
}

impl Show {
    pub fn new(id: String, path: String, name: String, zoom: f32, opacity: f32) -> Self {
        Self {
            id,
            path,
            name,
            zoom,
            opacity,
            at: None,
            folded: Default::default(),
            focus: Default::default(),
            menu: Default::default(),
        }
    }
}

fuyu_api::setters!(Show {
    with_at => at: Option<Point>,
    with_folded => folded: bool,
    with_focus => focus: bool,
    with_menu => menu: Vec<MenuEntry>,
});

/// Change a window. What is left out stays as it is.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Update {
    /// The window.
    pub id: String,
    /// Another picture. The zoom and the centre stay.
    pub path: Option<String>,
    /// A new zoom, about the centre.
    pub zoom: Option<f32>,
    /// From [`MIN_OPACITY`] to 1; less is raised to it.
    pub opacity: Option<f32>,
    /// Fold or unfold.
    pub folded: Option<bool>,
    /// Let the mouse through to what lies below. The window then gets no mouse or keys, so only
    /// this or [`PinWindows::hide`] can turn it off.
    pub click_through: Option<bool>,
    /// A new menu.
    pub menu: Option<Vec<MenuEntry>>,
}

impl Update {
    pub fn new(id: String) -> Self {
        Self { id, ..Self::default() }
    }
}

fuyu_api::setters!(Update {
    with_path => path: Option<String>,
    with_zoom => zoom: Option<f32>,
    with_opacity => opacity: Option<f32>,
    with_folded => folded: Option<bool>,
    with_click_through => click_through: Option<bool>,
    with_menu => menu: Option<Vec<MenuEntry>>,
});

/// One window, by your name for it.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Id {
    /// The window.
    pub id: String,
}

impl Id {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

/// A short line shown over a picture for a moment.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Say {
    /// The window.
    pub id: String,
    /// The line.
    pub text: String,
}

impl Say {
    pub const fn new(id: String, text: String) -> Self {
        Self { id, text }
    }
}

/// Hide or show all your windows.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Hide {
    /// Showing them again also turns click-through off.
    pub hidden: bool,
}

impl Hide {
    pub const fn new(hidden: bool) -> Self {
        Self { hidden }
    }
}

/// Let the user draw on a picture, in its window.
///
/// Enter keeps the marks; Escape first drops the selection, then leaves without keeping them.
/// The menu does not open meanwhile. When marks are kept, the picture with them is written to
/// `to` as a PNG and [`PinEvent::Annotated`] is sent; the window shows the old picture until
/// [`PinWindows::update`] gives it the new one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Annotate {
    /// The window.
    pub id: String,
    /// Where to write the picture with the marks.
    pub to: String,
}

impl Annotate {
    pub const fn new(id: String, to: String) -> Self {
        Self { id, to }
    }
}

/// How a window stands.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Shown {
    /// The window.
    pub id: String,
    /// The top left corner on the virtual desktop (physical pixels on Windows, logical points on
    /// macOS).
    pub at: Point,
    /// Screen pixels per picture pixel, also while folded.
    pub zoom: f32,
    /// From [`MIN_OPACITY`] to 1.
    pub opacity: f32,
    /// Folded to a small square.
    pub folded: bool,
    /// Physical pixels per logical pixel of the display it is on.
    pub scale: f32,
}

impl Shown {
    pub const fn new(id: String, at: Point, zoom: f32, opacity: f32, folded: bool, scale: f32) -> Self {
        Self { id, at, zoom, opacity, folded, scale }
    }
}

fuyu_api::setters!(Shown { with_folded => folded: bool });

/// Your windows.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Listed {
    /// The ones that are up, hidden or not.
    pub pins: Vec<Shown>,
    /// They are hidden.
    pub hidden: bool,
}

impl Listed {
    pub const fn new(pins: Vec<Shown>, hidden: bool) -> Self {
        Self { pins, hidden }
    }
}

/// What the user did to a window.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum PinEvent {
    /// Moved, zoomed, faded, folded or unfolded by hand, or brought back onto a display.
    Changed(Shown),
    /// A menu entry was chosen or its key pressed.
    #[non_exhaustive]
    Chosen {
        /// The window.
        id: String,
        /// The [`MenuEntry::id`].
        entry: String,
    },
    /// Marks were kept.
    #[non_exhaustive]
    Annotated {
        /// The window.
        id: String,
        /// The picture with the marks.
        path: String,
    },
    /// The system closed the window, not the plugin.
    #[non_exhaustive]
    Closed {
        /// The window.
        id: String,
    },
    #[serde(untagged)]
    Unknown(fuyu_api::Json),
}

impl PinEvent {
    pub fn chosen(id: String, entry: String) -> Self {
        Self::Chosen { id, entry }
    }

    pub fn annotated(id: String, path: String) -> Self {
        Self::Annotated { id, path }
    }

    pub fn closed(id: String) -> Self {
        Self::Closed { id }
    }
}

service! {
    /// Small windows that keep a picture on top.
    pub trait PinWindows as PinWindowV1 = "pin-window/v1" {
        /// Open a window, or change the one with this id. `not-found` if the picture is not
        /// there, `busy` past [`MAX_WINDOWS`].
        async fn show(Show) -> Shown;
        /// Change one. `not-found` if it is not up.
        async fn update(Update) -> Shown;
        /// Close one; answers whether it was up.
        async fn close(Id) -> bool;
        /// Show a short line over a picture.
        async fn say(Say) -> ();
        /// Hide or show all of yours.
        async fn hide(Hide) -> ();
        /// Draw on a picture.
        async fn annotate(Annotate) -> ();
        /// The windows that are up.
        async fn list(()) -> Listed;
        /// What the user does to them.
        event events -> PinEvent;
    }
}

/// One window of [`FakePinWindows`].
#[derive(Debug, Clone, PartialEq)]
pub struct FakePin {
    /// How it stands.
    pub shown: Shown,
    /// The picture.
    pub path: String,
    /// The accessible name.
    pub name: String,
    /// The menu.
    pub menu: Vec<MenuEntry>,
    /// The mouse goes through it.
    pub click_through: bool,
    /// It was asked to take the keyboard.
    pub focus: bool,
}

#[derive(Default)]
struct Desk {
    pins: Vec<FakePin>,
    hidden: bool,
    said: Vec<Say>,
    annotating: Vec<Annotate>,
}

/// Pin windows for plugin tests: nothing opens, everything is recorded.
#[derive(Default)]
pub struct FakePinWindows {
    desk: Mutex<Desk>,
}

impl FakePinWindows {
    /// The windows that are up, the oldest first.
    pub fn pins(&self) -> Vec<FakePin> {
        self.lock().pins.clone()
    }

    /// One window.
    pub fn pin(&self, id: &str) -> Option<FakePin> {
        self.lock().pins.iter().find(|pin| pin.shown.id == id).cloned()
    }

    /// Whether they are hidden.
    pub fn hidden(&self) -> bool {
        self.lock().hidden
    }

    /// Every line said so far.
    pub fn said(&self) -> Vec<Say> {
        self.lock().said.clone()
    }

    /// Every request to draw so far.
    pub fn annotations(&self) -> Vec<Annotate> {
        self.lock().annotating.clone()
    }

    /// Close everything, as when the main program quits.
    pub fn lose_all(&self) {
        let mut desk = self.lock();
        desk.pins.clear();
        desk.hidden = false;
    }

    fn lock(&self) -> MutexGuard<'_, Desk> {
        self.desk.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn zoomed(zoom: f32) -> f32 {
    if zoom.is_finite() { zoom.clamp(MIN_ZOOM, MAX_ZOOM) } else { 1.0 }
}

fn solid(opacity: f32) -> f32 {
    if opacity.is_finite() { opacity.clamp(MIN_OPACITY, 1.0) } else { 1.0 }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

fn gone(id: &str) -> Failure {
    Failure::new(Failure::NOT_FOUND, format!("there is no window {id}"))
}

impl PinWindows for FakePinWindows {
    fn show(&self, _caller: Caller, request: Show) -> BoxFuture<'_, Result<Shown, Failure>> {
        let mut desk = self.lock();
        let found = desk.pins.iter().position(|pin| pin.shown.id == request.id);
        if found.is_none() && desk.pins.len() >= MAX_WINDOWS {
            return done(Err(Failure::new("busy", "too many windows")));
        }
        let shown = Shown {
            id: request.id,
            at: request.at.unwrap_or(Point { x: 100, y: 100 }),
            zoom: zoomed(request.zoom),
            opacity: solid(request.opacity),
            folded: request.folded,
            scale: 1.0,
        };
        let pin = FakePin {
            shown: shown.clone(),
            path: request.path,
            name: request.name,
            menu: request.menu,
            click_through: false,
            focus: request.focus,
        };
        match found {
            Some(index) => desk.pins[index] = pin,
            None => desk.pins.push(pin),
        }
        done(Ok(shown))
    }

    fn update(&self, _caller: Caller, request: Update) -> BoxFuture<'_, Result<Shown, Failure>> {
        let mut desk = self.lock();
        let Some(pin) = desk.pins.iter_mut().find(|pin| pin.shown.id == request.id) else {
            return done(Err(gone(&request.id)));
        };
        if let Some(path) = request.path {
            pin.path = path;
        }
        if let Some(menu) = request.menu {
            pin.menu = menu;
        }
        pin.shown.zoom = request.zoom.map_or(pin.shown.zoom, zoomed);
        pin.shown.opacity = request.opacity.map_or(pin.shown.opacity, solid);
        pin.shown.folded = request.folded.unwrap_or(pin.shown.folded);
        pin.click_through = request.click_through.unwrap_or(pin.click_through);
        done(Ok(pin.shown.clone()))
    }

    fn close(&self, _caller: Caller, request: Id) -> BoxFuture<'_, Result<bool, Failure>> {
        let mut desk = self.lock();
        let before = desk.pins.len();
        desk.pins.retain(|pin| pin.shown.id != request.id);
        done(Ok(desk.pins.len() < before))
    }

    fn say(&self, _caller: Caller, request: Say) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().said.push(request);
        done(Ok(()))
    }

    fn hide(&self, _caller: Caller, request: Hide) -> BoxFuture<'_, Result<(), Failure>> {
        let mut desk = self.lock();
        desk.hidden = request.hidden;
        if !request.hidden {
            desk.pins.iter_mut().for_each(|pin| pin.click_through = false);
        }
        done(Ok(()))
    }

    fn annotate(&self, _caller: Caller, request: Annotate) -> BoxFuture<'_, Result<(), Failure>> {
        let mut desk = self.lock();
        if !desk.pins.iter().any(|pin| pin.shown.id == request.id) {
            return done(Err(gone(&request.id)));
        }
        desk.annotating.push(request);
        done(Ok(()))
    }

    fn list(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Listed, Failure>> {
        let desk = self.lock();
        let pins = desk.pins.iter().map(|pin| pin.shown.clone()).collect();
        done(Ok(Listed { pins, hidden: desk.hidden }))
    }
}

#[cfg(test)]
mod tests {
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn now<T>(mut work: BoxFuture<'_, Result<T, Failure>>) -> T {
        match work.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(Ok(value)) => value,
            _ => panic!("the fake answers at once"),
        }
    }

    #[test]
    fn the_fake_holds_the_same_floor_and_zoom_range_as_the_windows() {
        let fake = FakePinWindows::default();
        let show = Show {
            id: "a".to_owned(),
            path: "a.png".to_owned(),
            name: "a".to_owned(),
            at: None,
            zoom: 20.0,
            opacity: 0.0,
            folded: false,
            focus: false,
            menu: Vec::new(),
        };
        let shown = now(fake.show(Caller::default(), show));
        assert_eq!((shown.zoom, shown.opacity), (MAX_ZOOM, MIN_OPACITY));
        let update = Update {
            id: "a".to_owned(),
            zoom: Some(0.0),
            opacity: Some(0.05),
            ..Update::default()
        };
        let shown = now(fake.update(Caller::default(), update));
        assert_eq!((shown.zoom, shown.opacity), (MIN_ZOOM, MIN_OPACITY));
    }
}
