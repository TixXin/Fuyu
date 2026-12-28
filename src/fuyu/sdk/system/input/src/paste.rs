//! `paste/v1`: paste into the window the user came from, or into a specific window.
//!
//! Write the clipboard first and call [`Pasting::paste`], or use [`Pasting::paste_to`] and
//! [`Pasting::send_key`] to reach a specific window by id. When the target blocks pasting, type
//! the text with [`crate::keyboard::Keyboard::type_text`] instead.

use std::{
    collections::VecDeque,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

pub use fuyu_system_desktop::apps::App;

/// The service name.
pub const SERVICE: &str = "paste/v1";

fn preserve_by_default() -> bool {
    true
}

/// How to paste.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Paste {
    /// Whether to press Enter after pasting.
    #[serde(default)]
    pub enter: bool,
}

impl Paste {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Paste { with_enter => enter: bool });

/// Which key to press after pasting into a target window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum SubmitKey {
    /// Paste only; press nothing afterwards.
    #[default]
    None,
    /// Press `Enter`.
    Enter,
    /// Press `Ctrl+Enter` on Windows or `Command+Enter` on macOS.
    CommandEnter,
}

/// Paste text into a specific window of another program, optionally preserving the user's
/// clipboard and pressing a submit key afterwards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct PasteTo {
    /// Target [`fuyu_system_desktop::windows::Window::id`].
    pub window: u64,
    /// Plain text to write and paste; must not be empty or contain NUL.
    pub text: String,
    /// Key to press after pasting once focus and screen lock have been re-checked.
    #[serde(default)]
    pub submit: SubmitKey,
    /// Save the existing clipboard first, mark the temporary write as unrecorded so clipboard
    /// history skips it, and restore the saved clipboard afterwards if nothing else overwrote it
    /// meanwhile. Defaults to `true`.
    #[serde(default = "preserve_by_default")]
    pub preserve_clipboard: bool,
}

impl PasteTo {
    /// Creates a lossless paste request to `window` with no submit key.
    pub fn new(window: u64, text: impl Into<String>) -> Self {
        Self {
            window,
            text: text.into(),
            submit: SubmitKey::None,
            preserve_clipboard: true,
        }
    }
}

fuyu_api::setters!(PasteTo {
    with_window => window: u64,
    with_text => text: String,
    with_submit => submit: SubmitKey,
    with_preserve_clipboard => preserve_clipboard: bool,
});

/// A control key that [`Pasting::send_key`] may send to a specific window.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Key {
    /// `Escape` (`Esc`).
    #[default]
    #[serde(alias = "esc")]
    Escape,
}

/// Send a single control key to a specific window of another program.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct WindowKey {
    /// Target [`fuyu_system_desktop::windows::Window::id`].
    pub window: u64,
    /// Which key to send; defaults to [`Key::Escape`].
    #[serde(default)]
    pub key: Key,
}

impl WindowKey {
    /// Creates a request to send [`Key::Escape`] to `window`.
    pub const fn new(window: u64) -> Self {
        Self {
            window,
            key: Key::Escape,
        }
    }
}

fuyu_api::setters!(WindowKey {
    with_window => window: u64,
    with_key => key: Key,
});

/// What became of a paste or key delivery. For [`Pasting::paste`], the clipboard keeps what was
/// written to it; for [`Pasting::paste_to`] with `preserve_clipboard`, the previous clipboard is
/// restored if nothing else has replaced the pasted text meanwhile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Pasted {
    /// The paste shortcut or key was sent.
    Sent,
    /// The window runs as administrator, so it takes no keys from here.
    Elevated,
    /// The system does not let the main program press keys; on a Mac, Accessibility is missing.
    Unpermitted,
    /// There is no window to paste into, or the user moved to another one meanwhile. Nothing more
    /// was pressed from then on: no paste, or a paste without its submit key.
    NoTarget,
    /// The target is a password field or a password manager, so nothing was sent.
    Protected,
    /// The text was not put on the clipboard: the existing content could not be saved while
    /// preserving it, or the clipboard could not be written. Nothing was pressed.
    Unsaved,
    #[serde(other)]
    Unknown,
}

impl Pasted {
    /// Whether the keys were sent ([`Pasted::Sent`]).
    pub const fn is_sent(self) -> bool {
        matches!(self, Self::Sent)
    }
}

service! {
    /// Pasting or sending control keys into the program the user was in or a chosen window.
    pub trait Pasting as PasteV1 = "paste/v1" {
        /// Hands the keyboard back to the window the user came from and pastes. Works from a
        /// pop-up, an island page, a side wing, the tray card and a desktop card; without an open
        /// pop-up it needs a recent user action. `NoTarget` when that window does not come back.
        async fn paste(Paste) -> Pasted;
        /// The program a paste would go to: the one in front, or the one under Fuyu's own windows
        /// while a pop-up is open. None when it cannot be told.
        async fn target(()) -> Option<App>;
        /// Focuses `window`, writes `text` (preserving and restoring the user's clipboard when
        /// `preserve_clipboard` is true and skipping clipboard history), pastes, and presses
        /// `submit`, checking both before pasting and before `submit` that the screen is unlocked
        /// and `window` is still in front. Requires a recent user action (`unsupported` otherwise).
        async fn paste_to(PasteTo) -> Pasted;
        /// Focuses `window` and sends `key` (currently [`Key::Escape`]) after checking screen lock,
        /// focus, and password fields. Requires a recent user action (`unsupported` otherwise).
        async fn send_key(WindowKey) -> Pasted;
    }
}

#[derive(Default)]
struct State {
    asked: Vec<Paste>,
    pasted_to: Vec<PasteTo>,
    keys_sent: Vec<WindowKey>,
    answers: VecDeque<Pasted>,
    target: Option<App>,
}

/// A paste service for plugin tests: it remembers what was asked and answers what the test queued,
/// then [`Pasted::Sent`].
#[derive(Default)]
pub struct FakePasting {
    state: Mutex<State>,
    simulate_click: bool,
}

impl FakePasting {
    /// For [`fuyu_plugin::fake::Fake`], which does not mark calls as user actions: treats every
    /// [`Pasting::paste_to`] and [`Pasting::send_key`] call as triggered by a user click.
    pub fn for_clicks() -> Self {
        Self {
            simulate_click: true,
            ..Self::default()
        }
    }

    /// Queues the answer to one request.
    pub fn answer(&self, pasted: Pasted) {
        self.lock().answers.push_back(pasted);
    }

    /// Sets the program [`Pasting::target`] answers.
    pub fn aim(&self, app: Option<App>) {
        self.lock().target = app;
    }

    /// Every [`Pasting::paste`] asked for so far.
    pub fn asked(&self) -> Vec<Paste> {
        self.lock().asked.clone()
    }

    /// Every validated [`Pasting::paste_to`] asked for so far.
    pub fn pasted_to(&self) -> Vec<PasteTo> {
        self.lock().pasted_to.clone()
    }

    /// Every validated [`Pasting::send_key`] asked for so far.
    pub fn keys_sent(&self) -> Vec<WindowKey> {
        self.lock().keys_sent.clone()
    }

    fn check_user(&self, caller: &Caller) -> Result<(), Failure> {
        if !self.simulate_click && !caller.by_user {
            return Err(Failure::new(
                Failure::UNSUPPORTED,
                "a user action is required",
            ));
        }
        Ok(())
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Pasting for FakePasting {
    fn paste(&self, _caller: Caller, request: Paste) -> BoxFuture<'_, Result<Pasted, Failure>> {
        let mut state = self.lock();
        state.asked.push(request);
        let next = state.answers.pop_front();
        done(Ok(next.unwrap_or(Pasted::Sent)))
    }

    fn target(&self, _caller: Caller, _: ()) -> BoxFuture<'_, Result<Option<App>, Failure>> {
        let app = self.lock().target.clone();
        done(Ok(app))
    }

    fn paste_to(&self, caller: Caller, request: PasteTo) -> BoxFuture<'_, Result<Pasted, Failure>> {
        if let Err(failure) = self.check_user(&caller) {
            return done(Err(failure));
        }
        if request.text.is_empty() || request.text.contains('\0') {
            return done(Err(Failure::new(
                Failure::BAD_PARAMS,
                "text must not be empty or contain NUL",
            )));
        }
        let window = request.window;
        let mut state = self.lock();
        state.pasted_to.push(request);
        if window == 0 {
            return done(Ok(Pasted::NoTarget));
        }
        let next = state.answers.pop_front();
        done(Ok(next.unwrap_or(Pasted::Sent)))
    }

    fn send_key(
        &self,
        caller: Caller,
        request: WindowKey,
    ) -> BoxFuture<'_, Result<Pasted, Failure>> {
        if let Err(failure) = self.check_user(&caller) {
            return done(Err(failure));
        }
        let mut state = self.lock();
        state.keys_sent.push(request);
        if request.window == 0 {
            return done(Ok(Pasted::NoTarget));
        }
        let next = state.answers.pop_front();
        done(Ok(next.unwrap_or(Pasted::Sent)))
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use super::*;

    fn ready<T>(mut future: BoxFuture<'_, T>) -> T {
        match future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("fake must answer immediately"),
        }
    }

    fn user() -> Caller {
        Caller::of(&Arc::from("@a/agents")).with_by_user(true)
    }

    #[test]
    fn each_outcome_is_told_apart_on_the_wire() {
        let outcomes = [
            Pasted::Sent,
            Pasted::Elevated,
            Pasted::Unpermitted,
            Pasted::NoTarget,
            Pasted::Protected,
            Pasted::Unsaved,
        ];
        assert_eq!(
            serde_json::to_value(outcomes).unwrap(),
            serde_json::json!([
                "sent",
                "elevated",
                "unpermitted",
                "no-target",
                "protected",
                "unsaved"
            ])
        );
        assert!(Pasted::Sent.is_sent());
        assert!(!Pasted::Protected.is_sent());
        let request: Paste = serde_json::from_value(serde_json::json!({})).unwrap();
        assert_eq!(request, Paste { enter: false });
    }

    #[test]
    fn targeted_paste_and_window_key_defaults_and_fake_guards_hold() {
        let paste_to: PasteTo =
            serde_json::from_value(serde_json::json!({ "window": 42, "text": "hello" })).unwrap();
        assert_eq!(
            paste_to,
            PasteTo {
                window: 42,
                text: "hello".into(),
                submit: SubmitKey::None,
                preserve_clipboard: true,
            }
        );
        let cmd_enter: PasteTo = serde_json::from_value(serde_json::json!({
            "window": 9,
            "text": "ship it",
            "submit": "command-enter",
            "preserveClipboard": false
        }))
        .unwrap();
        assert_eq!(cmd_enter.submit, SubmitKey::CommandEnter);
        assert!(!cmd_enter.preserve_clipboard);

        let key: WindowKey = serde_json::from_value(serde_json::json!({ "window": 9 })).unwrap();
        assert_eq!(key, WindowKey::new(9));

        let fake = FakePasting::default();
        assert!(
            ready(fake.paste_to(Caller::default(), PasteTo::new(42, "hi")))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        assert!(
            ready(fake.send_key(Caller::default(), WindowKey::new(42)))
                .unwrap_err()
                .is(Failure::UNSUPPORTED)
        );
        assert!(
            ready(fake.paste_to(user(), PasteTo::new(42, "")))
                .unwrap_err()
                .is(Failure::BAD_PARAMS)
        );
        assert_eq!(
            ready(fake.paste_to(user(), PasteTo::new(0, "hi"))),
            Ok(Pasted::NoTarget)
        );
        assert_eq!(
            ready(fake.send_key(user(), WindowKey::new(0))),
            Ok(Pasted::NoTarget)
        );
        fake.answer(Pasted::Protected);
        assert_eq!(
            ready(fake.paste_to(
                user(),
                PasteTo::new(42, "hi").with_submit(SubmitKey::CommandEnter)
            )),
            Ok(Pasted::Protected)
        );
        assert_eq!(ready(fake.send_key(user(), WindowKey::new(42))), Ok(Pasted::Sent));
        assert_eq!(fake.pasted_to().len(), 2);
        assert_eq!(fake.keys_sent().len(), 2);
    }
}
