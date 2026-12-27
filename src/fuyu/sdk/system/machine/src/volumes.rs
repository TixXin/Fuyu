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

service! {
    /// The drives people plug in and pull out.
    pub trait Volumes as VolumesV1 = "volumes/v1" {
        /// The ones plugged in now, by their letter on Windows. No file on them is read. A card
        /// reader without a card is left out, and so are disk images that are open on a Mac.
        async fn external(()) -> Vec<Volume>;
        /// One was plugged in or pulled out. It may take a moment longer until it can be read.
        event changed -> ();
    }
}

/// A volumes service for plugin tests: it answers what the test put in.
#[derive(Default)]
pub struct FakeVolumes {
    now: Mutex<(Option<Vec<Volume>>, usize)>,
}

impl FakeVolumes {
    /// What is plugged in from here on. `None` makes asking fail.
    pub fn set(&self, volumes: Option<Vec<Volume>>) {
        self.lock().0 = volumes;
    }

    /// How often it was asked.
    pub fn asked(&self) -> usize {
        self.lock().1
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
}
