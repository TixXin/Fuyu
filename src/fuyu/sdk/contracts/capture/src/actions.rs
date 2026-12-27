//! `screenshot.actions/v1`: buttons other plugins add to a screenshot. The screenshot plugin
//! provides it.
//!
//! A plugin hands over its buttons with [`ScreenshotActions::set`]. The screenshot plugin keeps
//! them, also across restarts, and shows them where they belong: on the toolbar of the selection,
//! on the card after a capture and in the history. When the user presses one, its plugin gets
//! [`Run`] with the picture and tells how it went with [`ScreenshotActions::ran`].
//!
//! `run` goes to every plugin that watches it and wakes one that has been put away for being
//! idle, so check with [`Run::is_for`].
//!
//! # Adding a button
//!
//! ```
//! use fuyu_contracts_capture::actions::{Action, Actions, Ran, Run, ScreenshotActionsV1};
//! use fuyu_plugin::view::text;
//! use fuyu_plugin::{Cx, Env, Failure, Node, Plugin, Surface};
//! use serde::{Deserialize, Serialize};
//!
//! const ME: &str = "@me/sizes";
//! const TELL: &str = "tell";
//!
//! #[derive(Default, Serialize, Deserialize)]
//! struct Sizes;
//!
//! #[derive(Serialize, Deserialize)]
//! enum Act {
//!     #[serde(skip)]
//!     Offer,
//!     #[serde(skip)]
//!     Run(Run),
//!     #[serde(skip)]
//!     Offered(Result<(), Failure>),
//! }
//!
//! impl Sizes {
//!     fn offer(cx: &mut Cx<Act>) {
//!         let tell = Action::new().with_id(TELL.into()).with_title("Size".into()).with_icon("ruler".into());
//!         let screenshots = cx.service::<ScreenshotActionsV1>();
//!         let work = async move { screenshots.set(Default::default(), Actions::new(vec![tell])).await };
//!         cx.run(work, Act::Offered);
//!     }
//! }
//!
//! impl Plugin for Sizes {
//!     type Act = Act;
//!
//!     fn view(&self, _surface: &Surface, _env: &Env) -> Node {
//!         text("Sizes").into()
//!     }
//!
//!     fn start(&mut self, cx: &mut Cx<Act>) {
//!         cx.watch(ScreenshotActionsV1::wanted(), (), |()| Act::Offer);
//!         cx.watch(ScreenshotActionsV1::run(), (), Act::Run);
//!         Self::offer(cx);
//!     }
//!
//!     fn act(&mut self, act: Act, cx: &mut Cx<Act>) {
//!         match act {
//!             Act::Offer => Self::offer(cx),
//!             Act::Run(run) if run.is_for(ME, TELL) => {
//!                 let message = format!("{} × {}", run.picture.width, run.picture.height);
//!                 let ran = Ran::new(run.run).with_message(message);
//!                 let screenshots = cx.service::<ScreenshotActionsV1>();
//!                 cx.send(async move { screenshots.ran(Default::default(), ran).await.map(drop) });
//!             }
//!             Act::Offered(Err(failure)) => eprintln!("screenshots are not there: {failure}"),
//!             Act::Run(_) | Act::Offered(Ok(())) => {}
//!         }
//!     }
//! }
//! # fn main() {}
//! ```
//!
//! `set` fails with `not-ready` while the screenshot plugin is off or not installed. That is no
//! reason to stop: `wanted` comes when it needs the buttons.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use fuyu_system_capture::screen::Point;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "screenshot.actions/v1";
/// The most buttons one plugin can add.
pub const MAX_ACTIONS: usize = 4;
/// The most characters of [`Action::title`]; the rest is cut off.
pub const MAX_TITLE: usize = 24;
/// The most characters of [`Ran::message`] and [`Ran::problem`]; the rest is cut off.
pub const MAX_MESSAGE: usize = 200;
/// The most characters of [`Picture::text`].
pub const MAX_TEXT: usize = 12_000;
/// How long a plugin has to report with [`ScreenshotActions::ran`].
pub const RUN_MS: u32 = 60_000;

/// Where a button is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Place {
    /// The toolbar of the selection. There is room for a few only: the buttons with the smallest
    /// [`Action::order`] get it. Pressing one ends the selection.
    Toolbar,
    /// The card that appears after a capture.
    Card,
    /// The pictures in the history.
    History,
    #[serde(other)]
    Unknown,
}

/// One button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Action {
    /// Starts with a lower case letter, then lower case letters, digits, `.`, `_` and `-`, at most
    /// 63 characters. One plugin's ids do not clash with another's.
    pub id: String,
    /// What the button says, in the user's language. Not empty.
    pub title: String,
    /// The name of a [Lucide](https://lucide.dev/icons/) icon.
    pub icon: String,
    /// Smaller comes first, `-1000` to `1000`.
    pub order: i32,
    /// Where to show it: on the card and in the history unless said otherwise.
    pub places: Vec<Place>,
    /// A key that presses it while selecting, such as `t` or `ctrl-u`; empty for none. Left out
    /// when something else has the key.
    pub key: String,
    /// Read the text of the picture first and pass it as [`Picture::text`].
    pub reads_text: bool,
}

impl Action {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Action {
    with_id => id: String,
    with_title => title: String,
    with_icon => icon: String,
    with_order => order: i32,
    with_places => places: Vec<Place>,
    with_key => key: String,
    with_reads_text => reads_text: bool,
});

impl Default for Action {
    fn default() -> Self {
        Self {
            id: String::new(),
            title: String::new(),
            icon: String::new(),
            order: 100,
            places: vec![Place::Card, Place::History],
            key: String::new(),
            reads_text: false,
        }
    }
}

/// Every button of the calling plugin.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Actions {
    /// At most [`MAX_ACTIONS`]. They replace those given before; none takes them all away.
    pub actions: Vec<Action>,
}

impl Actions {
    pub const fn new(actions: Vec<Action>) -> Self {
        Self { actions }
    }
}

/// The picture a button was pressed for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Picture {
    /// The full path of a PNG file, with forward slashes. It belongs to the screenshot plugin and
    /// can be gone after [`ScreenshotActions::ran`]: copy it before reporting to keep it.
    pub path: String,
    /// Pixels across.
    pub width: u32,
    /// Pixels down.
    pub height: u32,
    /// Where its top left corner was captured on the virtual desktop: physical pixels on Windows,
    /// logical points on macOS. [`Picture::width`] and [`Picture::height`] count the pixels of
    /// the file on both. Only for [`Place::Toolbar`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
    /// The program that was in front when the capture started, or empty.
    pub app: String,
    /// The title of its window, or empty.
    pub title: String,
    /// The text in the picture when [`Action::reads_text`] is set, at most [`MAX_TEXT`]
    /// characters. Empty when there is none or it could not be read.
    pub text: String,
}

impl Picture {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Picture {
    with_path => path: String,
    with_width => width: u32,
    with_height => height: u32,
    with_at => at: Option<Point>,
    with_app => app: String,
    with_title => title: String,
    with_text => text: String,
});

/// The user pressed a button.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Run {
    /// Goes back in [`Ran::run`].
    pub run: u64,
    /// The plugin the button is from.
    pub plugin: String,
    /// Its [`Action::id`].
    pub action: String,
    /// Where it was pressed.
    pub place: Place,
    /// The picture.
    pub picture: Picture,
}

impl Run {
    pub const fn new(run: u64, plugin: String, action: String, place: Place, picture: Picture) -> Self {
        Self { run, plugin, action, place, picture }
    }
}

fuyu_api::setters!(Run { with_plugin => plugin: String, with_action => action: String });

impl Run {
    /// Whether this button of this plugin was pressed.
    pub fn is_for(&self, plugin: &str, action: &str) -> bool {
        self.plugin == plugin && self.action == action
    }
}

/// How a [`Run`] went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Ran {
    /// [`Run::run`].
    pub run: u64,
    /// Why it was not done, in the user's language. The user sees it and can try again.
    pub problem: Option<String>,
    /// Something to tell the user, such as "Added to your todos". Empty says nothing and takes
    /// the card away.
    #[serde(default)]
    pub message: String,
}

impl Ran {
    pub fn new(run: u64) -> Self {
        Self { run, ..Self::default() }
    }
}

fuyu_api::setters!(Ran { with_problem => problem: Option<String>, with_message => message: String });

service! {
    /// Buttons on screenshots, added by plugins.
    pub trait ScreenshotActions as ScreenshotActionsV1 = "screenshot.actions/v1" {
        /// Say which buttons the calling plugin has. Call it in `start`, each time.
        async fn set(Actions) -> ();
        /// Tell how a button press went; whether anybody still waited for it.
        async fn ran(Ran) -> bool;
        /// The user pressed a button.
        event run -> Run;
        /// The screenshot plugin may not know every button: set yours again.
        event wanted -> ();
    }
}

#[derive(Default)]
struct Held {
    actions: Vec<Action>,
    ran: Vec<Ran>,
    off: bool,
}

/// For tests of plugins that add a button: it keeps what the plugin says.
///
/// Press a button by sending the event: `fake.emit(ScreenshotActionsV1::run(), &Run::new(…))`, then
/// look at [`FakeScreenshotActions::reports`].
#[derive(Default)]
pub struct FakeScreenshotActions(Mutex<Held>);

impl FakeScreenshotActions {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The buttons there are now.
    pub fn actions(&self) -> Vec<Action> {
        self.lock().actions.clone()
    }

    /// Every report so far.
    pub fn reports(&self) -> Vec<Ran> {
        self.lock().ran.clone()
    }

    /// Whether calls fail with `not-ready`, as they do while the screenshot plugin is off.
    pub fn set_off(&self, off: bool) {
        self.lock().off = off;
    }

    fn check(&self) -> Result<MutexGuard<'_, Held>, Failure> {
        let held = self.lock();
        if held.off {
            return Err(Failure::new(
                Failure::NOT_READY,
                "the screenshot plugin is off",
            ));
        }
        Ok(held)
    }
}

impl ScreenshotActions for FakeScreenshotActions {
    fn set(&self, _caller: Caller, request: Actions) -> BoxFuture<'_, Result<(), Failure>> {
        let done = self.check().map(|mut held| held.actions = request.actions);
        Box::pin(async move { done })
    }

    fn ran(&self, _caller: Caller, request: Ran) -> BoxFuture<'_, Result<bool, Failure>> {
        let done = self.check().map(|mut held| {
            held.ran.push(request);
            true
        });
        Box::pin(async move { done })
    }
}
