//! `drag/v1`: carry files out of Fuyu with the mouse, the way a file is dragged out of a folder.
//!
//! Call it while the left button is still held down over a Fuyu window, from the `Start` point of
//! a canvas for example. A click is too late: the button is up by then. Rows and grid cells with
//! files need none of this, they can be dragged as they are.

use std::{
    collections::VecDeque,
    sync::{Mutex, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// The service name.
pub const SERVICE: &str = "drag/v1";

/// What to carry.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct DragFiles {
    /// Full paths of files and folders that exist. One that is relative or missing refuses the
    /// whole request, and nothing is dragged.
    pub files: Vec<String>,
}

impl DragFiles {
    pub fn new(files: impl IntoIterator<Item = impl Into<String>>) -> Self {
        Self {
            files: files.into_iter().map(Into::into).collect(),
        }
    }
}

/// How a drag ended. Only [`Dropped`](DragOutcome::Dropped) means another program took the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
#[non_exhaustive]
pub enum DragOutcome {
    /// Another program accepted the drop. Whether it copied the files or only took their paths
    /// cannot be told, so do not delete them.
    Dropped,
    /// Nothing was delivered: the user pressed Escape, let go where files are not taken or over
    /// one of Fuyu's own windows, or the drag was cut short.
    Cancelled,
    /// The left button was not held down over a Fuyu window, so no drag started.
    NotHeld,
    /// Another drag is still going on, so this one did not start.
    Busy,
    #[serde(other)]
    Unknown,
}

service! {
    /// Dragging files to other programs. Windows and macOS; elsewhere it answers `unsupported`.
    pub trait Dragging as DragV1 = "drag/v1" {
        /// Starts the drag and answers when it is over.
        async fn start(DragFiles) -> DragOutcome, within 600;
    }
}

/// A drag service for plugin tests: it remembers what was asked and answers what the test queued,
/// then [`DragOutcome::Cancelled`].
#[derive(Default)]
pub struct FakeDragging {
    asked: Mutex<Vec<DragFiles>>,
    answers: Mutex<VecDeque<DragOutcome>>,
}

impl FakeDragging {
    /// Queues the answer to one request.
    pub fn answer(&self, outcome: DragOutcome) {
        self.answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push_back(outcome);
    }

    /// Every drag asked for so far.
    pub fn asked(&self) -> Vec<DragFiles> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

impl Dragging for FakeDragging {
    fn start(&self, _caller: Caller, request: DragFiles) -> BoxFuture<'_, Result<DragOutcome, Failure>> {
        self.asked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(request);
        let next = self
            .answers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pop_front();
        Box::pin(async move { Ok(next.unwrap_or(DragOutcome::Cancelled)) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_outcome_is_told_apart_on_the_wire() {
        let outcomes = [
            DragOutcome::Dropped,
            DragOutcome::Cancelled,
            DragOutcome::NotHeld,
            DragOutcome::Busy,
        ];
        assert_eq!(
            serde_json::to_value(outcomes).unwrap(),
            serde_json::json!(["dropped", "cancelled", "not-held", "busy"])
        );
        let later: DragOutcome = serde_json::from_value(serde_json::json!("moved")).unwrap();
        assert_eq!(later, DragOutcome::Unknown);
    }
}
