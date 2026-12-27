use std::sync::Arc;

use gpui::SharedString;

#[derive(Clone, Debug)]
pub struct TrailId(Arc<()>);

impl TrailId {
    pub fn new() -> Self {
        Self(Arc::new(()))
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
