//! `keep-awake/v1`: whether Fuyu keeps the computer awake and why, and the phone that can ask for
//! it. The keep awake plugin provides it.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "keep-awake/v1";

/// How long [`KeepAwake::phone`] counts, in milliseconds. While a phone is connected, say it again
/// at least every minute: a plugin that was turned off or crashed then counts as no phone.
pub const PHONE_LEASE_MS: u64 = 180_000;

/// Whether a phone is connected.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Phone {
    /// A phone is connected right now.
    pub connected: bool,
    /// Keep the computer awake for as long as it is, whether or not an agent runs and also on
    /// battery. Without it a connected phone only lets running agents keep the computer awake.
    pub keep_awake: bool,
}

impl Phone {
    pub const fn new(connected: bool, keep_awake: bool) -> Self {
        Self { connected, keep_awake }
    }
}

/// What keeps the computer awake. Any one of the three is enough.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Status {
    /// Something below keeps it awake.
    pub active: bool,
    /// An agent is running or waits for the user.
    pub agent: bool,
    /// The user turned it on.
    pub manual: bool,
    /// The phone asked for it.
    pub phone: bool,
    /// The screen stays on too.
    pub display: bool,
    /// When what the user turned on ends, milliseconds since the Unix epoch; none without an end.
    pub until_ms: Option<u64>,
}

impl Status {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Status {
    with_active => active: bool,
    with_agent => agent: bool,
    with_manual => manual: bool,
    with_phone => phone: bool,
    with_display => display: bool,
    with_until_ms => until_ms: Option<u64>,
});

service! {
    /// Keeping the computer awake.
    pub trait KeepAwake as KeepAwakeV1 = "keep-awake/v1" {
        /// Tell whether a phone is connected. The latest call counts, for [`PHONE_LEASE_MS`].
        async fn phone(Phone) -> ();
        /// What keeps the computer awake now.
        async fn status(()) -> Status;
        /// The same, told again whenever it changes.
        state status -> Status;
    }
}

/// For tests of plugins that use it: it records what was told and answers what the test set.
#[derive(Default)]
pub struct FakeKeepAwake {
    held: Mutex<(Vec<Phone>, Status)>,
}

impl FakeKeepAwake {
    /// Everything told about the phone so far.
    pub fn phones(&self) -> Vec<Phone> {
        self.lock().0.clone()
    }

    /// What `status` answers from here on.
    pub fn set_status(&self, status: Status) {
        self.lock().1 = status;
    }

    fn lock(&self) -> MutexGuard<'_, (Vec<Phone>, Status)> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl KeepAwake for FakeKeepAwake {
    fn phone(&self, _caller: Caller, request: Phone) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().0.push(request);
        Box::pin(async { Ok(()) })
    }

    fn status(&self, _caller: Caller, _request: ()) -> BoxFuture<'_, Result<Status, Failure>> {
        let status = self.lock().1;
        Box::pin(async move { Ok(status) })
    }
}
