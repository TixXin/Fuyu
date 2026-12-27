//! `screenshots/v1`: hand a picture to the screenshot plugin as if it had just been captured, so
//! that every picture is saved in the same folder, under the same kind of name and in the same
//! format, and is found in the same history.

use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "screenshots/v1";
/// The failure code when the folder the user chose for screenshots is not a full path.
pub const BAD_FOLDER: &str = "save-folder";

/// What becomes of the picture besides going into the history.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum Then {
    /// It is copied to the clipboard.
    #[default]
    Copy,
    /// It is saved as a file where the user wants screenshots.
    Save,
    #[serde(other)]
    Unknown,
}

/// A finished picture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Take {
    /// The full path of a picture file. It is copied before the call answers, so the file may be
    /// removed right after.
    pub path: String,
    /// What becomes of it.
    pub then: Then,
}

impl Take {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Take { with_path => path: String, with_then => then: Then });

/// The picture was taken on. The user sees the same card as after a capture.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
#[non_exhaustive]
pub struct Taken {
    /// For [`Then::Save`]: the full path of the new file, with forward slashes.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

impl Taken {
    pub fn new() -> Self {
        Self::default()
    }
}

fuyu_api::setters!(Taken { with_path => path: Option<String> });

service! {
    /// Pictures treated as screenshots.
    pub trait Screenshots as ScreenshotsV1 = "screenshots/v1" {
        /// Copy or save a picture and keep it in the history. Fails with [`BAD_FOLDER`] when it
        /// cannot be saved where the user wants it.
        async fn take(Take) -> Taken;
    }
}

#[derive(Default)]
struct Held {
    taken: Vec<Take>,
    failure: Option<Failure>,
}

/// Screenshots for plugin tests: it records what was handed over.
#[derive(Default)]
pub struct FakeScreenshots(Mutex<Held>);

impl FakeScreenshots {
    fn lock(&self) -> MutexGuard<'_, Held> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Every picture handed over so far.
    pub fn taken(&self) -> Vec<Take> {
        self.lock().taken.clone()
    }

    /// Let calls fail, for example with `not-ready` as while the screenshot plugin is off.
    pub fn set_failure(&self, failure: Option<Failure>) {
        self.lock().failure = failure;
    }
}

impl Screenshots for FakeScreenshots {
    fn take(&self, _caller: Caller, request: Take) -> BoxFuture<'_, Result<Taken, Failure>> {
        let answer = {
            let mut held = self.lock();
            if let Some(failure) = held.failure.clone() {
                Err(failure)
            } else {
                let path = (request.then == Then::Save)
                    .then(|| "C:/Users/test/Pictures/shot.png".to_owned());
                held.taken.push(request);
                Ok(Taken { path })
            }
        };
        Box::pin(async move { answer })
    }
}
