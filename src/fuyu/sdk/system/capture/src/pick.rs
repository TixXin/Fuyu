//! `screen-pick/v1`: let the user pick a part of the frozen screen.
//!
//! The main program takes a picture of every display, covers the displays with those pictures
//! and lets the user drag a rectangle, click a window and draw on it. The plugin only says what
//! the cover offers and receives the finished picture.
//!
//! [`ScreenPick::open`] returns at once. Everything the user then does arrives as a
//! [`ScreenPickV1::picked`] event that only the plugin which opened the cover receives. After
//! [`What::Done`] or [`What::Button`] the cover stays until the plugin answers with
//! [`ScreenPick::finish`] or, for a button, [`ScreenPick::redact`] or [`ScreenPick::patch`];
//! until then further button presses are dropped. `Esc` closes the cover, also while the plugin has not answered; with
//! drawings on it the first press only warns and a second one within a few seconds closes.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

use crate::screen::Rect;

/// The service name.
pub const SERVICE: &str = "screen-pick/v1";

/// The most buttons one cover can offer.
pub const MAX_BUTTONS: usize = 12;

/// The most areas one [`Redact`] can cover.
pub const MAX_REDACTIONS: usize = 512;

/// The most patches one [`Patching`] can lay.
pub const MAX_PATCHES: usize = 512;

/// The most characters all the patches of one [`Patching`] can hold together.
pub const MAX_PATCH_CHARS: usize = 100_000;

/// A drawing tool of the cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Tool {
    /// A rectangle.
    Rect,
    /// An ellipse.
    Ellipse,
    /// A straight line.
    Line,
    /// An arrow.
    Arrow,
    /// Freehand.
    Pen,
    /// A highlighter.
    Highlighter,
    /// Text.
    Text,
    /// Pixelation.
    Mosaic,
    /// Blur.
    Blur,
    /// Darken everything outside a rectangle.
    Spotlight,
    /// A magnifying glass.
    Magnify,
    /// Numbered circles.
    Number,
}

/// How thick a tool draws.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Level {
    /// Thin.
    Thin,
    /// Medium.
    #[default]
    Medium,
    /// Thick.
    Thick,
}

/// How rectangles and ellipses are filled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Fill {
    /// Outline only.
    #[default]
    None,
    /// A see-through fill.
    Soft,
    /// An opaque fill.
    Solid,
}

/// What the tools start with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Style {
    /// The colour as `0xRRGGBB`.
    pub color: u32,
    /// The thickness.
    pub level: Level,
    /// The fill of shapes.
    pub fill: Fill,
    /// Whether text gets a box behind it.
    pub boxed: bool,
}

impl Style {
    pub const fn new(color: u32, level: Level, fill: Fill, boxed: bool) -> Self {
        Self { color, level, fill, boxed }
    }
}

fuyu_api::setters!(Style { with_color => color: u32, with_level => level: Level });

/// A button of the plugin on the cover's toolbar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Button {
    /// Comes back in [`What::Button`].
    pub id: String,
    /// The name of an icon, as in the plugin's view.
    pub icon: String,
    /// What the button is called, already in the user's language.
    pub name: String,
    /// A key that presses it, such as `t` or `ctrl-s`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
}

impl Button {
    pub fn new(id: String, icon: String, name: String) -> Self {
        Self { id, icon, name, key: None }
    }
}

fuyu_api::setters!(Button { with_key => key: Option<String> });

/// What is already selected when the cover opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Chosen {
    /// A rectangle of the virtual desktop. Ignored if no display holds it.
    Area(Rect),
    /// The whole display the pointer is on.
    PointerDisplay,
}

/// Cover the screen.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Open {
    /// Finish as soon as the mouse button is released, without a toolbar.
    pub quick: bool,
    /// Only whole windows can be picked.
    pub windows_only: bool,
    /// Draw guide lines through the pointer.
    pub guides: bool,
    /// Show the list of keys.
    pub hints: bool,
    /// The tools of the toolbar.
    pub tools: Vec<Tool>,
    /// What the tools start with.
    pub style: Option<Style>,
    /// The plugin's buttons, at most [`MAX_BUTTONS`].
    pub buttons: Vec<Button>,
    /// What is selected from the start.
    pub chosen: Option<Chosen>,
    /// When the picked rectangle is one window's frame and nothing was drawn on it, take that
    /// window alone, without the windows covering it. It is taken at the moment of picking,
    /// not when the screen froze. [`Shot::isolated`] says whether it happened.
    pub isolate_window: bool,
}

impl Open {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Open {
    with_quick => quick: bool,
    with_windows_only => windows_only: bool,
    with_guides => guides: bool,
    with_hints => hints: bool,
    with_tools => tools: Vec<Tool>,
    with_style => style: Option<Style>,
    with_buttons => buttons: Vec<Button>,
    with_chosen => chosen: Option<Chosen>,
    with_isolate_window => isolate_window: bool,
});

/// The cover is on its way.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Opened {
    /// Names this cover in events and answers. Never reused.
    pub session: u64,
}

impl Opened {
    pub const fn new(session: u64) -> Self {
        Self { session }
    }
}

/// The picture the user picked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Shot {
    /// A PNG with the drawings on it, for `blob/v1`. It belongs to the plugin; release it when
    /// done.
    pub blob: u64,
    /// Where on the virtual desktop it was picked, in the units of `screen/v1`.
    pub area: Rect,
    /// The display it was picked on, as in `screen/v1`.
    pub display: String,
    /// The window it shows, if the rectangle is that window's frame, as in `screen/v1`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<String>,
    /// The picture is of the window alone, as [`Open::isolate_window`] asked. It stays `false`,
    /// with the picture cut from the frozen screen, when something was drawn, the window could
    /// not be captured or its size differs from the rectangle.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub isolated: bool,
}

impl Shot {
    pub fn new(blob: u64, area: Rect, display: String) -> Self {
        Self { blob, area, display, window: None, isolated: false }
    }
}

fuyu_api::setters!(Shot {
    with_area => area: Rect,
    with_display => display: String,
    with_window => window: Option<String>,
    with_isolated => isolated: bool,
});

/// Scroll an area of the live screen and join what passes by into one long picture, down or to
/// the right.
///
/// The main program frames the area, leaves it usable and shows a control bar beside it. It can
/// scroll by itself; scrolling by hand also counts. The picture arrives as [`What::Done`], or as
/// [`What::Button`] with [`SAVE`] when the user asked to save it. Either one ends the session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct LongShot {
    /// A rectangle of the virtual desktop, such as [`Shot::area`].
    pub area: Rect,
}

impl LongShot {
    pub const fn new(area: Rect) -> Self {
        Self { area }
    }
}

/// The [`What::Button::button`] of a long picture the user wants saved.
pub const SAVE: &str = "save";

/// What the user did on the cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum What {
    /// The usual finish: `Enter`, a double click, or the release of a quick pick.
    Done(Shot),
    /// One of the plugin's buttons.
    #[non_exhaustive]
    Button {
        /// Its [`Button::id`].
        button: String,
        /// The picture as it is now.
        shot: Shot,
    },
    /// The colour under the pointer was asked for. The cover stays.
    #[non_exhaustive]
    Color {
        /// As `#RRGGBB`.
        color: String,
    },
    /// The list of keys was shown or hidden.
    #[non_exhaustive]
    Hints {
        /// Whether it is shown now.
        shown: bool,
    },
    /// The user chose another colour, thickness, fill or text box on the toolbar. Keep it and
    /// pass it as [`Open::style`] next time.
    #[non_exhaustive]
    Styled {
        /// What the tools draw with now.
        style: Style,
    },
    /// The user gave up. The cover is gone.
    Cancelled,
    /// No cover could be shown, or the picture could not be kept. The cover is gone unless
    /// [`What::Failed::open`] says it is still there.
    #[non_exhaustive]
    Failed {
        /// Why, for the log.
        reason: String,
        /// Whether the user can try again on the same cover.
        open: bool,
    },
    #[serde(untagged)]
    Unknown(fuyu_api::Json),
}

impl What {
    pub fn button(button: String, shot: Shot) -> Self {
        Self::Button { button, shot }
    }

    pub fn color(color: String) -> Self {
        Self::Color { color }
    }

    pub fn hints(shown: bool) -> Self {
        Self::Hints { shown }
    }

    pub fn styled(style: Style) -> Self {
        Self::Styled { style }
    }

    pub fn failed(reason: String, open: bool) -> Self {
        Self::Failed { reason, open }
    }
}

/// One thing that happened on a cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Picked {
    /// The cover, as in [`Opened::session`].
    pub session: u64,
    /// What happened.
    pub what: What,
}

impl Picked {
    pub const fn new(session: u64, what: What) -> Self {
        Self { session, what }
    }
}

/// Black out parts of the picture that the latest [`What::Button`] delivered, for instance what
/// looks like a password. The fill is solid, so nothing of what it covers can be read back. The
/// user sees it and can remove it with a click. The cover stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Redact {
    /// The cover.
    pub session: u64,
    /// Rectangles in pixels of that picture, at most [`MAX_REDACTIONS`]. Empty is allowed and
    /// only says the button press is answered.
    pub areas: Vec<Rect>,
}

impl Redact {
    pub const fn new(session: u64, areas: Vec<Rect>) -> Self {
        Self { session, areas }
    }
}

/// Text laid over a part of the picture.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Patch {
    /// The part it covers, in pixels of the picture.
    pub area: Rect,
    /// What is written on it.
    pub text: String,
    /// How tall the letters should be, in pixels of the picture. They are made smaller if the
    /// text does not fit.
    pub size: u32,
}

impl Patch {
    pub const fn new(area: Rect, text: String, size: u32) -> Self {
        Self { area, text, size }
    }
}

/// Lay text over the picture that the latest [`What::Button`] delivered, for instance its
/// translation. Each patch covers its area with the colour around it and writes the text on top.
///
/// They replace the patches laid before; asking for exactly those that are shown takes them away,
/// so that one button can switch between both. The user can undo them, and they are gone when the
/// rectangle is moved. The cover stays.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Patching {
    /// The cover.
    pub session: u64,
    /// At most [`MAX_PATCHES`]. Empty takes the shown ones away.
    pub patches: Vec<Patch>,
    /// Said on the cover, already in the user's language. Empty says nothing.
    pub notice: String,
}

impl Patching {
    pub const fn new(session: u64, patches: Vec<Patch>, notice: String) -> Self {
        Self { session, patches, notice }
    }
}

/// What becomes of the cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Then {
    /// Take it away. No [`What::Cancelled`] follows.
    Close,
    /// Keep it for another try.
    GoOn {
        /// Said on the cover, already in the user's language. Empty says nothing.
        notice: String,
    },
}

/// The plugin's answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Finish {
    /// The cover.
    pub session: u64,
    /// What becomes of it.
    pub then: Then,
}

impl Finish {
    pub const fn new(session: u64, then: Then) -> Self {
        Self { session, then }
    }
}

service! {
    /// Let the user pick a part of the frozen screen.
    pub trait ScreenPick as ScreenPickV1 = "screen-pick/v1" {
        /// Cover the screen. Fails with `busy` while another cover is open, and on macOS with
        /// `os-permission` when Screen Recording is not allowed. The first such failure brings up
        /// the system's question, a later one the page in System Settings.
        async fn open(Open) -> Opened;
        /// Take a long picture of a scrolled area. Fails with `busy` while a cover or another
        /// long picture is open.
        async fn long(LongShot) -> Opened;
        /// Black out parts of the picked picture.
        async fn redact(Redact) -> ();
        /// Lay text over parts of the picked picture.
        async fn patch(Patching) -> ();
        /// Close the cover or let the user go on.
        async fn finish(Finish) -> ();
        /// What the user does on the cover this plugin opened.
        event picked -> Picked;
    }
}

/// A pick service for plugin tests: it records what the plugin asked for. Events are sent by the
/// test itself.
#[derive(Default)]
pub struct FakeScreenPick {
    opens: Mutex<Vec<Open>>,
    longs: Mutex<Vec<LongShot>>,
    redactions: Mutex<Vec<Redact>>,
    patchings: Mutex<Vec<Patching>>,
    finishes: Mutex<Vec<Finish>>,
    busy: Mutex<bool>,
}

impl FakeScreenPick {
    /// The covers asked for, oldest first. Their sessions count from 1.
    pub fn opens(&self) -> Vec<Open> {
        lock(&self.opens).clone()
    }

    /// The long pictures asked for, oldest first. Their sessions count from 1001.
    pub fn longs(&self) -> Vec<LongShot> {
        lock(&self.longs).clone()
    }

    /// The redactions asked for, oldest first.
    pub fn redactions(&self) -> Vec<Redact> {
        lock(&self.redactions).clone()
    }

    /// The patches asked for, oldest first.
    pub fn patchings(&self) -> Vec<Patching> {
        lock(&self.patchings).clone()
    }

    /// The answers given, oldest first.
    pub fn finishes(&self) -> Vec<Finish> {
        lock(&self.finishes).clone()
    }

    /// Whether [`ScreenPick::open`] fails with `busy`.
    pub fn set_busy(&self, busy: bool) {
        *lock(&self.busy) = busy;
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl ScreenPick for FakeScreenPick {
    fn open(&self, _caller: Caller, request: Open) -> BoxFuture<'_, Result<Opened, Failure>> {
        if *lock(&self.busy) {
            return done(Err(Failure::new("busy", "the screen is being picked")));
        }
        let mut opens = lock(&self.opens);
        opens.push(request);
        done(Ok(Opened {
            session: opens.len() as u64,
        }))
    }

    fn long(&self, _caller: Caller, request: LongShot) -> BoxFuture<'_, Result<Opened, Failure>> {
        if *lock(&self.busy) {
            return done(Err(Failure::new("busy", "the screen is being picked")));
        }
        let mut longs = lock(&self.longs);
        longs.push(request);
        done(Ok(Opened {
            session: 1000 + longs.len() as u64,
        }))
    }

    fn redact(&self, _caller: Caller, request: Redact) -> BoxFuture<'_, Result<(), Failure>> {
        lock(&self.redactions).push(request);
        done(Ok(()))
    }

    fn patch(&self, _caller: Caller, request: Patching) -> BoxFuture<'_, Result<(), Failure>> {
        lock(&self.patchings).push(request);
        done(Ok(()))
    }

    fn finish(&self, _caller: Caller, request: Finish) -> BoxFuture<'_, Result<(), Failure>> {
        lock(&self.finishes).push(request);
        done(Ok(()))
    }
}
