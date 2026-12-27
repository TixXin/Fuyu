//! `pins/v1`: keep pictures on top of everything, provided by the pins plugin.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use fuyu_system_capture::screen::Point;
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "pins/v1";

/// Pin a picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Pin {
    /// The full path of a picture file. It is copied before the call answers, so the file may be
    /// removed right after.
    pub path: String,
    /// The top left corner on the virtual desktop (physical pixels on Windows, logical points on
    /// macOS), for example where it was captured. Without it the picture appears by the pointer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<Point>,
}

impl Pin {
    pub fn new(path: String) -> Self {
        Self { path, ..Self::default() }
    }
}

fuyu_api::setters!(Pin { with_at => at: Option<Point> });

/// The picture was taken on.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Pinned {
    /// The id of its window.
    pub id: String,
}

impl Pinned {
    pub const fn new(id: String) -> Self {
        Self { id }
    }
}

service! {
    /// Pictures kept on top.
    pub trait Pins as PinsV1 = "pins/v1" {
        /// Pin a picture.
        async fn pin(Pin) -> Pinned;
    }
}

/// Pins for plugin tests: it records what was asked.
#[derive(Default)]
pub struct FakePins {
    pinned: Mutex<Vec<Pin>>,
}

impl FakePins {
    /// Every picture pinned so far.
    pub fn pinned(&self) -> Vec<Pin> {
        self.lock().clone()
    }

    fn lock(&self) -> MutexGuard<'_, Vec<Pin>> {
        self.pinned.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Pins for FakePins {
    fn pin(&self, _caller: Caller, request: Pin) -> BoxFuture<'_, Result<Pinned, Failure>> {
        let id = {
            let mut pinned = self.lock();
            pinned.push(request);
            format!("pin-{}", pinned.len())
        };
        Box::pin(async move { Ok(Pinned { id }) })
    }
}
