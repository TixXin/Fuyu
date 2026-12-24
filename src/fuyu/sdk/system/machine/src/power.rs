//! `power/v1`: sleep and screen lock.

use std::sync::atomic::{AtomicBool, Ordering};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "power/v1";

/// Whether the screen is locked.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Locked {
    /// Whether it is locked.
    pub locked: bool,
}

service! {
    /// Sleep and screen lock.
    pub trait Power as PowerV1 = "power/v1" {
        /// Whether the screen is locked.
        async fn is_locked(()) -> Locked;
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
}

impl FakePower {
    /// Whether the screen counts as locked from here on.
    pub fn set_locked(&self, locked: bool) {
        self.locked.store(locked, Ordering::SeqCst);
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
}
