//! `screen/v1`: the connected displays, their brightness and pictures of what they show.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "screen/v1";

/// A rectangle of the virtual desktop: physical pixels on Windows, logical points on macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Rect {
    /// The left edge; negative for a display left of the primary one.
    pub x: i32,
    /// The top edge.
    pub y: i32,
    /// The width.
    pub width: i32,
    /// The height.
    pub height: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self { x, y, width, height }
    }
}

fuyu_api::setters!(Rect { with_x => x: i32, with_y => y: i32, with_width => width: i32, with_height => height: i32 });

/// One display.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Display {
    /// Stays the same while the display is connected.
    pub id: String,
    /// The whole display.
    pub bounds: Rect,
    /// The part not covered by the taskbar, menu bar or dock.
    pub work_area: Rect,
    /// Physical pixels per logical pixel.
    pub scale: f32,
    /// Whether this is the primary display.
    pub primary: bool,
}

impl Display {
    pub const fn new(id: String, bounds: Rect, work_area: Rect, scale: f32, primary: bool) -> Self {
        Self { id, bounds, work_area, scale, primary }
    }
}

/// All connected displays.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Displays {
    /// In no particular order.
    pub displays: Vec<Display>,
}

impl Displays {
    pub const fn new(displays: Vec<Display>) -> Self {
        Self { displays }
    }
}

/// The brightness of the built-in panel, or of an external monitor on Windows if there is no
/// panel. On macOS only a built-in display is supported; external displays fail with
/// `unsupported`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Brightness {
    /// From 0 to 1.
    pub level: f32,
    /// Whether [`SetBrightness`] can change it.
    pub settable: bool,
}

impl Brightness {
    pub const fn new(level: f32, settable: bool) -> Self {
        Self { level, settable }
    }
}

fuyu_api::setters!(Brightness { with_level => level: f32 });

/// Set the brightness.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct SetBrightness {
    /// From 0 to 1.
    pub level: f32,
}

impl SetBrightness {
    pub const fn new(level: f32) -> Self {
        Self { level }
    }
}

/// What subscribers of the brightness are told: either a reading or why there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct BrightnessState {
    /// The reading, if the brightness can be read.
    pub now: Option<Brightness>,
    /// Why it cannot be read. It is tried again every minute.
    pub problem: Option<String>,
}

impl BrightnessState {
    pub fn new(now: Option<Brightness>) -> Self {
        Self { now, problem: None }
    }
}

fuyu_api::setters!(BrightnessState { with_problem => problem: Option<String> });

/// What a picture is taken of.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Source {
    /// One whole display, by [`Display::id`].
    Display(String),
    /// A rectangle of the virtual desktop. It may cross displays; what lies outside every
    /// display comes out black.
    Region(Rect),
    /// One window, by [`Target::window`], even where other windows cover it. A window that
    /// forbids being captured fails instead of coming out black.
    Window(String),
}

/// Take a picture. It is a PNG the main program keeps; pixels never travel to the plugin.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Capture {
    /// What to take a picture of.
    pub source: Source,
    /// Also save it here: a path with forward slashes, in a folder that exists. A file already
    /// there is replaced. Required where the main program keeps no blobs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<String>,
    /// Keep the system's shadow around a [`Source::Window`]; ignored for the other sources.
    /// macOS only: the picture is then larger than [`Captured::area`], which stays the window
    /// itself. Elsewhere the call fails with `unsupported`.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub window_shadow: bool,
}

impl Capture {
    pub fn new(source: Source) -> Self {
        Self { source, to: None, window_shadow: false }
    }
}

fuyu_api::setters!(Capture { with_to => to: Option<String>, with_window_shadow => window_shadow: bool });

/// A picture that was taken.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Captured {
    /// Where on the virtual desktop it was taken. On Windows its width and height are the
    /// picture's; on macOS the PNG is at the display's backing pixel resolution
    /// ([`Display::scale`] pixels per point).
    pub area: Rect,
    /// The PNG, for `blob/v1`. Release it when done.
    pub blob: Option<u64>,
    /// Where it was saved, if [`Capture::to`] asked for it.
    pub path: Option<String>,
}

impl Captured {
    pub fn new(area: Rect) -> Self {
        Self { area, blob: None, path: None }
    }
}

fuyu_api::setters!(Captured { with_blob => blob: Option<u64>, with_path => path: Option<String> });

/// A point of the virtual desktop: physical pixels on Windows, logical points on macOS.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Point {
    /// From the left.
    pub x: i32,
    /// From the top.
    pub y: i32,
}

impl Point {
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
}

/// The colour shown at a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Color {
    /// Red.
    pub r: u8,
    /// Green.
    pub g: u8,
    /// Blue.
    pub b: u8,
}

impl Color {
    pub const fn new(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b }
    }
}

/// Ask what can be picked on the screen.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct ReadTargets {
    /// Also read the controls inside the frontmost windows. This can take a few seconds, so
    /// ask without it first. On macOS `parts` stays empty without the Accessibility
    /// permission.
    pub controls: bool,
}

impl ReadTargets {
    pub const fn new(controls: bool) -> Self {
        Self { controls }
    }
}

/// One window that is on screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Target {
    /// The window, for [`Source::Window`]. It is reused after the window closes.
    pub window: String,
    /// Its visible frame.
    pub bounds: Rect,
    /// The frames of the controls inside it, cut to `bounds`; empty unless asked for.
    pub parts: Vec<Rect>,
}

impl Target {
    pub const fn new(window: String, bounds: Rect, parts: Vec<Rect>) -> Self {
        Self { window, bounds, parts }
    }
}

/// The windows on screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Targets {
    /// The frontmost first. Minimized and hidden windows are left out.
    pub windows: Vec<Target>,
}

impl Targets {
    pub const fn new(windows: Vec<Target>) -> Self {
        Self { windows }
    }
}

service! {
    /// The connected displays, their brightness and pictures of what they show.
    pub trait Screen as ScreenV1 = "screen/v1" {
        /// All displays.
        async fn displays(()) -> Displays;
        /// The brightness.
        async fn brightness(()) -> Brightness;
        /// Change the brightness.
        async fn set_brightness(SetBrightness) -> ();
        /// Take a picture of a display, a rectangle or a window. On macOS this requires the
        /// Screen Recording permission (`os-permission`) and shows the system capture indicator.
        /// Without it only a display brings up the system's question; a rectangle or a window
        /// just fails.
        async fn capture(Capture) -> Captured;
        /// The colour shown at one point. On macOS this requires the Screen Recording permission.
        async fn pixel(Point) -> Color;
        /// The windows on screen and, if asked, the controls in them.
        async fn targets(ReadTargets) -> Targets;
        /// The displays, sent again when one is added, removed or changed.
        state displays -> Displays;
        /// The brightness, sent again when it changes.
        state brightness -> BrightnessState;
    }
}

/// A screen service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeScreen {
    displays: Mutex<Vec<Display>>,
    brightness: Mutex<Option<Brightness>>,
    windows: Mutex<Vec<Target>>,
    color: Mutex<Option<Color>>,
    captures: Mutex<Vec<Capture>>,
}

impl FakeScreen {
    /// The connected displays from here on.
    pub fn set_displays(&self, displays: Vec<Display>) {
        *lock(&self.displays) = displays;
    }

    /// The brightness from here on; without it brightness calls fail with `unsupported`.
    pub fn set_reading(&self, brightness: Brightness) {
        *lock(&self.brightness) = Some(brightness);
    }

    /// The windows on screen from here on, the frontmost first.
    pub fn set_windows(&self, windows: Vec<Target>) {
        *lock(&self.windows) = windows;
    }

    /// The colour of every point from here on; without it `pixel` fails with `unsupported`.
    pub fn set_color(&self, color: Color) {
        *lock(&self.color) = Some(color);
    }

    /// The pictures asked for so far, oldest first. The fake writes no file; the blob ids it
    /// gives count from 1.
    pub fn captures(&self) -> Vec<Capture> {
        lock(&self.captures).clone()
    }

    fn area(&self, source: &Source) -> Result<Rect, Failure> {
        let found = match source {
            Source::Display(id) => lock(&self.displays)
                .iter()
                .find(|display| display.id == *id)
                .map(|display| display.bounds),
            Source::Region(area) => Some(*area),
            Source::Window(id) => lock(&self.windows)
                .iter()
                .find(|target| target.window == *id)
                .map(|target| target.bounds),
        };
        found.ok_or_else(|| Failure::new(Failure::NOT_FOUND, "no such display or window"))
    }

    fn reading(&self, change: impl FnOnce(&mut Brightness)) -> Result<Brightness, Failure> {
        let mut held = lock(&self.brightness);
        let brightness = held
            .as_mut()
            .ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "the brightness cannot be read"))?;
        change(brightness);
        Ok(*brightness)
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Screen for FakeScreen {
    fn displays(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Displays, Failure>> {
        done(Ok(Displays {
            displays: lock(&self.displays).clone(),
        }))
    }

    fn brightness(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Brightness, Failure>> {
        done(self.reading(|_| {}))
    }

    fn set_brightness(
        &self,
        _caller: Caller,
        request: SetBrightness,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        done(self.reading(|now| now.level = request.level).map(drop))
    }

    fn capture(&self, _caller: Caller, request: Capture) -> BoxFuture<'_, Result<Captured, Failure>> {
        let taken = self.area(&request.source).map(|area| {
            let mut captures = lock(&self.captures);
            let path = request.to.clone();
            captures.push(request);
            Captured {
                area,
                blob: Some(captures.len() as u64),
                path,
            }
        });
        done(taken)
    }

    fn pixel(&self, _caller: Caller, _request: Point) -> BoxFuture<'_, Result<Color, Failure>> {
        done((*lock(&self.color))
            .ok_or_else(|| Failure::new(Failure::UNSUPPORTED, "the screen cannot be read")))
    }

    fn targets(
        &self,
        _caller: Caller,
        request: ReadTargets,
    ) -> BoxFuture<'_, Result<Targets, Failure>> {
        let mut windows = lock(&self.windows).clone();
        if !request.controls {
            windows.iter_mut().for_each(|target| target.parts.clear());
        }
        done(Ok(Targets { windows }))
    }
}
