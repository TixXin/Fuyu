use std::sync::Arc;

use futures::stream::BoxStream;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Runtime {
    Rust,
    Node,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
    pub runtime: Runtime,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Plan {
    pub items: Vec<Item>,
    pub manual: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    Starting,
    Safe,
    Storage,
    Pending,
    Missing,
    Damaged,
    Skipped,
    WaitingForMarket,
    Complete,
    Ready(Arc<Plan>),
}

pub type Respond = Arc<dyn Fn() + Send + Sync>;

#[derive(Clone)]
pub struct Notice {
    pub state: State,
    pub confirm: Option<Respond>,
    pub skip: Option<Respond>,
}

#[must_use]
pub struct Subscription {
    pub initial: Notice,
    pub changes: BoxStream<'static, Notice>,
}
