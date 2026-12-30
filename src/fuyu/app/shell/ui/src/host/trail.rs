use std::{ops::ControlFlow, sync::Arc};

use futures::future::BoxFuture;
use gpui::SharedString;

use super::AnswerOutcome;

pub type TrailSubmission = ControlFlow<TrailReply, Result<BoxFuture<'static, AnswerOutcome>, AnswerOutcome>>;

#[derive(Clone, Debug)]
pub struct TrailId(Arc<bool>);

impl TrailId {
    pub fn new() -> Self {
        Self::for_entry(true)
    }

    pub fn for_entry(interactive: bool) -> Self {
        Self(Arc::new(interactive))
    }

    pub fn interactive(&self) -> bool {
        *self.0
    }
}

impl Default for TrailId {
    fn default() -> Self {
        Self::new()
    }
}

impl PartialEq for TrailId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for TrailId {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TrailReply {
    Rejected,
    Accepted,
    Open(SharedString),
}

#[cfg(test)]
mod tests {
    use super::TrailId;

    #[test]
    fn existing_constructors_keep_distinct_interactive_bindings() {
        let id = TrailId::new();
        let other = TrailId::default();
        assert!(id.interactive());
        assert!(other.interactive());
        assert_ne!(id, other);
        let display = TrailId::for_entry(false);
        let held = display.clone();
        assert_eq!(display, held);
        assert!(!held.interactive());
        assert_ne!(held, TrailId::for_entry(false));
    }
}
