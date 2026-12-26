//! `power/v1`: sleep, screen lock, the charger, and keeping the computer awake.
//!
//! Watching [`PowerV1::awake`] is what keeps the computer awake; there is nothing to give back.
//! Unwatch, and it may sleep again. The hold belongs to your plugin: turning the plugin off,
//! removing it, or Fuyu ending releases it. While your plugin is only started again (an update, a
//! crash, a rest while idle) it stays, and goes away unless `start` watches with the same
//! [`KeepAwake`] again. Watch twice with different values for two holds that end separately.

use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "power/v1";

/// Whether the screen is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Locked {
    /// Whether it is locked.
    pub locked: bool,
}

impl Locked {
    pub const fn new(locked: bool) -> Self {
        Self { locked }
    }
}

/// Keep the computer from falling asleep by itself. Closing the lid or choosing Sleep still works.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct KeepAwake {
    /// Keep the screen on too.
    pub display: bool,
    /// Why, in a word or two. The system lists it, such as in `powercfg /requests` or
    /// `pmset -g assertions`.
    pub reason: String,
}

impl KeepAwake {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(KeepAwake { with_display => display: bool, with_reason => reason: String });

/// How a request to stay awake went.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Awake {
    /// The computer stays awake for you.
    pub held: bool,
    /// When this hold began, milliseconds since the Unix epoch. The same number after your plugin
    /// started again means the hold was kept; another one means Fuyu or your plugin was off.
    pub since_ms: u64,
    /// Why the system refused. Unwatch and watch again to try again.
    pub problem: Option<String>,
}

impl Awake {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Awake {
    with_held => held: bool,
    with_since_ms => since_ms: u64,
    with_problem => problem: Option<String>,
});

/// Where the power comes from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Source {
    /// It runs on its battery. A computer without one never does.
    pub battery: bool,
}

impl Source {
    pub const fn new(battery: bool) -> Self {
        Self { battery }
    }
}

service! {
    /// Sleep, screen lock, the charger, and keeping the computer awake.
    pub trait Power as PowerV1 = "power/v1" {
        /// Whether the screen is locked.
        async fn is_locked(()) -> Locked;
        /// Whether it runs on its battery.
        async fn source(()) -> Source;
        /// Keeps the computer awake for as long as you watch.
        state awake(KeepAwake) -> Awake;
        /// The charger was plugged in or pulled out. Begins with how it is now.
        state source -> Source;
        /// The computer is about to sleep.
        event sleep -> ();
        /// The computer woke up.
        event wake -> ();
        /// The screen was locked.
        event lock -> ();
        /// The screen was unlocked.
        event unlock -> ();
    }
}

/// A power service for plugin tests.
#[derive(Default)]
pub struct FakePower {
    locked: AtomicBool,
    battery: AtomicBool,
}

impl FakePower {
    /// Whether the screen counts as locked from here on.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
    }

    /// Whether it counts as running on its battery from here on.
    pub fn set_battery(&self, battery: bool) {
        self.battery.store(battery, Ordering::SeqCst);
    }
}

impl Power for FakePower {
    fn is_locked(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Locked, Failure>> {
        Box::pin(async move {
            Ok(Locked {
                locked: self.locked.load(Ordering::SeqCst),
            })
        })
    }

    fn source(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Source, Failure>> {
        Box::pin(async move {
            Ok(Source {
                battery: self.battery.load(Ordering::SeqCst),
            })
        })
    }
}
