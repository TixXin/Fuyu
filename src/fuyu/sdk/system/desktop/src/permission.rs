//! `os-permission/v1`: what the operating system has granted to Fuyu, and the page of its
//! settings where the rest is granted.
//!
//! Asking never brings up a dialog of the system. Every plugin gets the same answers, and nothing
//! is kept about who asked. A plugin that hears `missing` says so only when the user did the thing
//! that needs the permission, not when a page is opened.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "os-permission/v1";

/// Pasting for the user, reading the selected text, picking one terminal window, the unread
/// counts of chat programs.
pub const ACCESSIBILITY: &str = "accessibility";
/// Screenshots, translating a part of the screen, picking colours. The system wants Fuyu to be
/// reopened after it is allowed.
pub const SCREEN_RECORDING: &str = "screen-recording";
/// Controlling Music and Spotify, switching terminal tabs. It is granted for one program at a
/// time, so [`About::target`] names it.
pub const AUTOMATION: &str = "automation";
/// The clipboard history. macOS has it from 15.4 on.
pub const PASTEBOARD: &str = "pasteboard";
/// Reminders while the island is off or an app is full screen.
pub const NOTIFICATIONS: &str = "notifications";
/// Reading the passwords the old version kept. The system does not tell without asking.
pub const KEYCHAIN: &str = "keychain";
/// Reading the Desktop, Downloads and Documents. The system does not tell without asking.
pub const FILES_AND_FOLDERS: &str = "files-and-folders";
/// Recording audio from the microphone.
pub const MICROPHONE: &str = "microphone";

/// Every permission there is. A failure with the code `os-permission` starts its message with one
/// of these.
pub const NAMES: [&str; 8] = [
    ACCESSIBILITY,
    SCREEN_RECORDING,
    AUTOMATION,
    PASTEBOARD,
    NOTIFICATIONS,
    KEYCHAIN,
    FILES_AND_FOLDERS,
    MICROPHONE,
];

/// How a permission stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum State {
    /// It is allowed.
    Granted,
    /// It is not allowed, or the user has not been asked yet.
    Missing,
    /// This system has no such permission. Always the answer on Windows.
    NotNeeded,
    /// 系统没告诉我们，或当前开发包还不认识这个结果。
    #[serde(other)]
    Unknown,
}

/// The permission to look at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct About {
    /// One of [`NAMES`].
    pub name: String,
    /// Only for [`AUTOMATION`]: the bundle id or the full path of the program to be controlled.
    /// The answer is `unknown` without it and while that program is not running.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
}

impl About {
    pub fn new(name: String) -> Self {
        Self { name, target: None }
    }
}

fuyu_api::setters!(About { with_target => target: Option<String> });

/// The page of the system settings to open.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Page {
    /// One of [`NAMES`].
    pub name: String,
}

impl Page {
    pub const fn new(name: String) -> Self {
        Self { name }
    }
}

/// A permission that no longer stands as it did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Changed {
    /// One of [`NAMES`].
    pub name: String,
    /// The [`About::target`] it was asked with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    /// How it stands now.
    pub state: State,
}

impl Changed {
    pub fn new(name: String, state: State) -> Self {
        Self { name, state, target: None }
    }
}

fuyu_api::setters!(Changed { with_target => target: Option<String> });

service! {
    /// What the operating system has granted, and where to grant it.
    pub trait OsPermission as OsPermissionV1 = "os-permission/v1" {
        /// How a permission stands. It only looks and never brings up a dialog. Fails with
        /// `bad-params` for a name that is not one of [`NAMES`].
        async fn state(About) -> State;
        /// Open the page of the system settings where the permission is granted. A second time
        /// for the same name within 10 seconds opens nothing and answers as done. Fails with
        /// `unsupported` where there is no such page: for [`KEYCHAIN`], and on Windows for
        /// everything but [`NOTIFICATIONS`].
        async fn open_settings(Page) -> ();
        /// A permission stands otherwise than before. It is only looked at while something is
        /// missing: every 2 seconds for 3 minutes after the settings were opened, every 30
        /// seconds otherwise.
        event changed -> Changed;
    }
}

/// A permission service for plugin tests. What the test did not set is as on Windows: not needed,
/// with a page to open only for [`NOTIFICATIONS`].
#[derive(Default)]
pub struct FakeOsPermission {
    state: Mutex<FakeState>,
}

#[derive(Default)]
struct FakeState {
    set: BTreeMap<(String, Option<String>), State>,
    opened: Vec<String>,
}

impl FakeOsPermission {
    /// How the permission stands from here on, for one program or, with no target, for all that
    /// were not set by themselves.
    pub fn set(&self, name: &str, target: Option<&str>, state: State) {
        let key = (name.to_owned(), target.map(str::to_owned));
        self.lock().set.insert(key, state);
    }

    /// The name of every page opened so far.
    pub fn opened(&self) -> Vec<String> {
        self.lock().opened.clone()
    }

    fn lock(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn known(name: &str) -> Result<(), Failure> {
    NAMES
        .contains(&name)
        .then_some(())
        .ok_or_else(|| Failure::new(Failure::BAD_PARAMS, "no such permission"))
}

impl OsPermission for FakeOsPermission {
    fn state(&self, _caller: Caller, request: About) -> BoxFuture<'_, Result<State, Failure>> {
        let answer = known(&request.name).map(|()| {
            let state = self.lock();
            let own = (request.name.clone(), request.target);
            let found = state.set.get(&own);
            let found = found.or_else(|| state.set.get(&(request.name, None)));
            found.copied().unwrap_or(State::NotNeeded)
        });
        Box::pin(async move { answer })
    }

    fn open_settings(&self, _caller: Caller, request: Page) -> BoxFuture<'_, Result<(), Failure>> {
        let answer = known(&request.name).and_then(|()| {
            let mut state = self.lock();
            let has_page = request.name == NOTIFICATIONS
                || (request.name != KEYCHAIN
                    && state
                        .set
                        .iter()
                        .any(|((name, _), now)| *name == request.name && *now != State::NotNeeded));
            if !has_page {
                return Err(Failure::new(Failure::UNSUPPORTED, "no page to open here"));
            }
            state.opened.push(request.name);
            Ok(())
        });
        Box::pin(async move { answer })
    }
}

#[cfg(test)]
mod tests {
    use std::{
        sync::Arc,
        task::{Context, Poll, Waker},
    };

    use fuyu_api::{Contract, Parts, Wire};

    use super::*;

    fn call(wire: &Arc<dyn Wire>, method: &str, body: &str) -> Result<String, String> {
        let body = body.as_bytes().to_vec();
        let mut answer = wire.call(Caller::default(), method, body, Parts::default());
        let mut context = Context::from_waker(Waker::noop());
        let Poll::Ready(answered) = answer.as_mut().poll(&mut context) else {
            panic!("the fake answers at once");
        };
        answered
            .map(|bytes| String::from_utf8(bytes).unwrap())
            .map_err(|failure| failure.code)
    }

    #[test]
    fn the_names_are_the_ones_failures_carry() {
        assert_eq!(
            NAMES,
            [
                "accessibility",
                "screen-recording",
                "automation",
                "pasteboard",
                "notifications",
                "keychain",
                "files-and-folders",
                "microphone",
            ]
        );
    }

    #[test]
    fn the_fake_answers_what_it_was_told_and_is_as_windows_for_the_rest() {
        let fake = Arc::new(FakeOsPermission::default());
        let wire = OsPermissionV1::serve(fake.clone());
        let accessibility = r#"{"name":"accessibility"}"#;
        assert_eq!(
            call(&wire, "state", accessibility),
            Ok(r#""not-needed""#.into())
        );
        assert_eq!(
            call(&wire, "open_settings", accessibility),
            Err("unsupported".into())
        );
        fake.set(ACCESSIBILITY, None, State::Missing);
        fake.set(AUTOMATION, Some("com.apple.Music"), State::Granted);
        assert_eq!(
            call(&wire, "state", accessibility),
            Ok(r#""missing""#.into())
        );
        let music = r#"{"name":"automation","target":"com.apple.Music"}"#;
        assert_eq!(call(&wire, "state", music), Ok(r#""granted""#.into()));
        let other = r#"{"name":"automation","target":"com.spotify.client"}"#;
        assert_eq!(call(&wire, "state", other), Ok(r#""not-needed""#.into()));
        assert_eq!(
            call(&wire, "open_settings", accessibility),
            Ok("null".into())
        );
        assert_eq!(fake.opened(), ["accessibility"]);
        assert_eq!(
            call(&wire, "open_settings", r#"{"name":"notifications"}"#),
            Ok("null".into())
        );
        fake.set(KEYCHAIN, None, State::Unknown);
        let keychain = r#"{"name":"keychain"}"#;
        assert_eq!(
            call(&wire, "open_settings", keychain),
            Err("unsupported".into())
        );
        let nothing = r#"{"name":"camera"}"#;
        for method in ["state", "open_settings"] {
            assert_eq!(call(&wire, method, nothing), Err("bad-params".into()));
        }
        let microphone = r#"{"name":"microphone"}"#;
        assert_eq!(call(&wire, "state", microphone), Ok(r#""not-needed""#.into()));
        assert_eq!(call(&wire, "open_settings", microphone), Err("unsupported".into()));
        fake.set(MICROPHONE, None, State::Missing);
        assert_eq!(call(&wire, "state", microphone), Ok(r#""missing""#.into()));
        assert_eq!(call(&wire, "open_settings", microphone), Ok("null".into()));
        assert_eq!(fake.opened(), ["accessibility", "notifications", "microphone"]);
    }
}
