//! `hotkey/v1`: global shortcuts.
//!
//! A shortcut is written as `Ctrl+Alt+Shift+Win+Key`. Only function keys, `PrintScreen` and `Pause`
//! work without a modifier.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "hotkey/v1";

/// The most shortcuts one plugin can hold at once.
pub const MAX_HOTKEYS: usize = 64;
/// The longest id, in bytes.
pub const MAX_ID: usize = 128;
/// How long recording waits for a shortcut, in milliseconds.
pub const RECORD_LIMIT_MS: u64 = 60_000;

/// Claim a shortcut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Register {
    /// Chosen by the plugin; registering the same id again replaces the shortcut.
    pub id: String,
    /// For example `Ctrl+Alt+T`.
    pub accelerator: String,
    /// Take `Win+V` or `PrintScreen` away from Windows.
    #[serde(default)]
    pub force: bool,
}

/// Give a shortcut back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Unregister {
    /// The id given to [`Register`] or [`Grab`].
    pub id: String,
}

/// Hold `Esc` for a short while, until [`Unregister`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Grab {
    /// Chosen by the plugin.
    pub id: String,
}

/// Ask which of these shortcuts cannot be claimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Check {
    /// The shortcuts to try.
    pub accelerators: Vec<String>,
}

/// Why a shortcut cannot be claimed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// It is not a shortcut.
    Invalid,
    /// Another program or Windows holds it.
    Taken,
}

/// A shortcut that cannot be claimed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflict {
    /// As it was asked.
    pub accelerator: String,
    /// Why.
    pub reason: Reason,
}

/// The answer to [`Check`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Conflicts {
    /// Only the ones that cannot be claimed.
    pub conflicts: Vec<Conflict>,
}

/// A registered shortcut went down or came up.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Hit {
    /// The id given when it was claimed.
    pub id: String,
}

/// What the user pressed while recording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Recorded {
    /// None when the user cancelled or nothing was pressed in time.
    pub accelerator: Option<String>,
}

service! {
    /// Global shortcuts.
    pub trait Hotkey as HotkeyV1 = "hotkey/v1" {
        /// Claim a shortcut.
        async fn register(Register) -> ();
        /// Give a shortcut or a grabbed `Esc` back.
        async fn unregister(Unregister) -> ();
        /// Which of these cannot be claimed.
        async fn conflicts(Check) -> Conflicts;
        /// Listen for the next shortcut the user presses while a Fuyu window is in front, for a
        /// settings page. Keys pressed elsewhere, and `Shift` with an ordinary key, are never taken.
        async fn record(()) -> ();
        /// Stop listening.
        async fn stop_recording(()) -> ();
        /// Hold `Esc`.
        async fn grab(Grab) -> ();
        /// One of your shortcuts went down.
        event pressed -> Hit;
        /// It came up again.
        event released -> Hit;
        /// Recording ended.
        event recorded -> Recorded;
    }
}

/// A hotkey service for plugin tests: it remembers what was claimed and never presses anything.
#[derive(Default)]
pub struct FakeHotkey {
    held: Mutex<Vec<Register>>,
    taken: Mutex<Vec<String>>,
}

impl FakeHotkey {
    /// The shortcuts claimed and not given back.
    pub fn held(&self) -> Vec<Register> {
        lock(&self.held).clone()
    }

    /// Claiming this one fails with `busy` from here on.
    pub fn set_taken(&self, accelerator: &str) {
        lock(&self.taken).push(accelerator.to_owned());
    }

    fn drop_id(&self, id: &str) {
        lock(&self.held).retain(|held| held.id != id);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn done<'a, T: Send + 'a>(result: Result<T, Failure>) -> BoxFuture<'a, Result<T, Failure>> {
    Box::pin(async move { result })
}

impl Hotkey for FakeHotkey {
    fn register(&self, _caller: Caller, request: Register) -> BoxFuture<'_, Result<(), Failure>> {
        if lock(&self.taken).contains(&request.accelerator) {
            return done(Err(Failure::new("busy", "another program holds it")));
        }
        self.drop_id(&request.id);
        lock(&self.held).push(request);
        done(Ok(()))
    }

    fn unregister(
        &self,
        _caller: Caller,
        request: Unregister,
    ) -> BoxFuture<'_, Result<(), Failure>> {
        self.drop_id(&request.id);
        done(Ok(()))
    }

    fn conflicts(
        &self,
        _caller: Caller,
        request: Check,
    ) -> BoxFuture<'_, Result<Conflicts, Failure>> {
        let taken = lock(&self.taken);
        let conflicts = request
            .accelerators
            .into_iter()
            .filter(|accelerator| taken.contains(accelerator))
            .map(|accelerator| Conflict {
                accelerator,
                reason: Reason::Taken,
            })
            .collect();
        done(Ok(Conflicts { conflicts }))
    }

    fn record(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        done(Ok(()))
    }

    fn stop_recording(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<(), Failure>> {
        done(Ok(()))
    }

    fn grab(&self, _caller: Caller, _request: Grab) -> BoxFuture<'_, Result<(), Failure>> {
        done(Ok(()))
    }
}
