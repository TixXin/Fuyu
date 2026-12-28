use std::sync::Arc;

use futures::future::BoxFuture;

#[derive(Debug)]
struct Choice {
    original: bool,
    wanted: bool,
}

#[derive(Clone, Debug)]
pub struct PauseRequest(Arc<Choice>);

impl PauseRequest {
    pub fn new(original: bool, wanted: bool) -> Self {
        Self(Arc::new(Choice { original, wanted }))
    }

    pub fn original(&self) -> bool {
        self.0.original
    }

    pub fn wanted(&self) -> bool {
        self.0.wanted
    }

    pub(super) fn unavailable(self) -> PauseReply {
        Box::pin(async move {
            PauseReceipt { request: self, outcome: PauseOutcome::Unavailable, current: None }
        })
    }
}

impl PartialEq for PauseRequest {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for PauseRequest {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PauseOutcome {
    Saved,
    Unchanged,
    Conflict,
    InvalidData,
    Unavailable,
    WriteFailed,
    Unconfirmed,
}

#[must_use]
#[derive(Debug, PartialEq, Eq)]
pub struct PauseReceipt {
    pub request: PauseRequest,
    pub outcome: PauseOutcome,
    pub current: Option<bool>,
}

pub type PauseReply = BoxFuture<'static, PauseReceipt>;
