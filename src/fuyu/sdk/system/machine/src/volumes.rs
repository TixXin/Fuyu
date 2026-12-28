//! `volumes/v1`: the drives people plug in and pull out.
//!
//! Watch [`VolumesV1::changed`] and ask for [`Volumes::external`] again when it comes; there is no
//! need to ask on a timer.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "volumes/v1";

/// One USB stick, memory card or external disk.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
#[non_exhaustive]
pub struct Volume {
    /// Where it is, such as `E:/`, or `/Volumes/Photos` on a Mac.
    pub root: String,
    /// The name people gave it; empty without one.
    pub label: String,
    /// Such as `exFAT`; empty when it cannot be read.
    pub file_system: String,
    /// The serial number it got when it was formatted, on a Mac its UUID; empty when it cannot be
    /// read.
    pub serial: String,
    /// Its size, when it can be read.
    pub total_bytes: Option<u64>,
    /// What is free on it, when it can be read.
    pub free_bytes: Option<u64>,
}

impl Volume {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Volume {
    with_root => root: String,
    with_label => label: String,
    with_file_system => file_system: String,
    with_serial => serial: String,
    with_total_bytes => total_bytes: Option<u64>,
    with_free_bytes => free_bytes: Option<u64>,
});

/// Which drive to take out.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Eject {
    /// A [`Volume::root`] that `external` answered.
    pub root: String,
}

impl Eject {
    pub fn new(root: String) -> Self {
        Self { root }
    }
}

service! {
    /// The drives people plug in and pull out.
    pub trait Volumes as VolumesV1 = "volumes/v1" {
        /// The ones plugged in now, by their letter on Windows. No file on them is read. A card
        /// reader without a card is left out, and so are disk images that are open on a Mac.
        async fn external(()) -> Vec<Volume>;
        /// Take one out safely, with the other parts of the same disk: when it answers, it can be
        /// pulled. Requires a recent user action (`by_user`), otherwise `unsupported`. `busy` if
        /// something still uses it, `protected` for the drive the system runs on and for drives
        /// that are not external, `not-found` if nothing is there.
        async fn eject(Eject) -> (), within 60;
        /// One was plugged in or pulled out. It may take a moment longer until it can be read.
        event changed -> ();
    }
}

/// A volumes service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeVolumes {
    now: Mutex<(Option<Vec<Volume>>, usize)>,
    ejecting: Mutex<Ejecting>,
}

#[derive(Default)]
struct Ejecting {
    done: Vec<String>,
    refuse: Option<Failure>,
    every_call_is_a_click: bool,
}

impl FakeVolumes {
    /// For simulated hosts that do not fill [`Caller::by_user`]: treats every call as a user
    /// action.
    pub fn for_clicks() -> Self {
        let fake = Self::default();
        fake.ejecting().every_call_is_a_click = true;
        fake
    }

    /// The roots taken out so far.
    pub fn ejected(&self) -> Vec<String> {
        self.ejecting().done.clone()
    }

    /// Every `eject` fails like this from here on; `None` lets them through again.
    pub fn refuse_eject(&self, failure: Option<Failure>) {
        self.ejecting().refuse = failure;
    }

    /// What is plugged in from here on. `None` makes asking fail.
    pub fn set(&self, volumes: Option<Vec<Volume>>) {
        self.lock().0 = volumes;
    }

    /// How often it was asked.
    pub fn asked(&self) -> usize {
        self.lock().1
    }

    fn take_out(&self, by_user: bool, root: &str) -> Result<(), Failure> {
        let mut ejecting = self.ejecting();
        if !by_user && !ejecting.every_call_is_a_click {
            return Err(Failure::new(Failure::UNSUPPORTED, "a user action is required"));
        }
        if let Some(failure) = &ejecting.refuse {
            return Err(failure.clone());
        }
        let mut now = self.lock();
        let found = now.0.as_mut().and_then(|volumes| {
            let at = volumes.iter().position(|volume| volume.root == root)?;
            Some(volumes.remove(at))
        });
        if found.is_none() {
            return Err(Failure::new("not-found", "no external drive is there"));
        }
        ejecting.done.push(root.to_owned());
        Ok(())
    }

    fn ejecting(&self) -> MutexGuard<'_, Ejecting> {
        self.ejecting.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock(&self) -> MutexGuard<'_, (Option<Vec<Volume>>, usize)> {
        self.now.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Volumes for FakeVolumes {
    fn external(
        &self,
        _caller: Caller,
        _request: (),
    ) -> BoxFuture<'_, Result<Vec<Volume>, Failure>> {
        let mut now = self.lock();
        now.1 += 1;
        let answer = now
            .0
            .clone()
            .ok_or_else(|| Failure::new(Failure::TIMEOUT, "the drives did not answer"));
        Box::pin(async move { answer })
    }

    fn eject(&self, caller: Caller, request: Eject) -> BoxFuture<'_, Result<(), Failure>> {
        let done = self.take_out(caller.by_user, &request.root);
        Box::pin(async move { done })
    }
}
