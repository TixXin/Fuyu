mod target;
#[cfg(test)]
mod tests;

use std::sync::{
    Arc, Mutex, MutexGuard, PoisonError, Weak,
    atomic::{AtomicBool, Ordering},
};

use tokio::sync::watch;

pub use target::{LookField, PluginLocation, SaveTarget};

#[derive(Debug)]
struct Order {
    window: u64,
    number: u64,
    overflowed: AtomicBool,
}

#[derive(Clone, Debug)]
pub struct SaveId(Arc<Order>);

impl PartialEq for SaveId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SaveId {}

impl SaveId {
    pub fn window(&self) -> u64 {
        self.0.window
    }

    pub fn number(&self) -> u64 {
        self.0.number
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    NotWritten,
    NeedsCheck,
    Unknown,
    Saved,
    Cancelled,
}

impl SaveOutcome {
    pub fn needs_attention(self) -> bool {
        !matches!(self, Self::Saved | Self::Cancelled)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveIssue {
    pub id: SaveId,
    pub target: SaveTarget,
    pub outcome: Option<SaveOutcome>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveSnapshot {
    pub revision: u64,
    pub entries: Vec<SaveIssue>,
    pub omitted: u64,
    pub omitted_pending: u64,
}

#[derive(Default)]
struct State {
    window: u64,
    number: u64,
    snapshot: SaveSnapshot,
}

impl SaveSnapshot {
    fn make_room(&mut self) {
        if self.entries.len() < SaveIssues::LIMIT {
            return;
        }
        let index = self.entries.iter().position(|entry| entry.outcome.is_some_and(|done| !done.needs_attention()))
            .or_else(|| self.entries.iter().position(|entry| entry.outcome.is_some()))
            .unwrap_or(0);
        let removed = self.entries.remove(index);
        match removed.outcome {
            None => {
                removed.id.0.overflowed.store(true, Ordering::Relaxed);
                self.omitted_pending += 1;
            }
            Some(done) if done.needs_attention() => self.omitted += 1,
            Some(_) => {}
        }
    }

    fn finish(&mut self, id: &SaveId, outcome: SaveOutcome) -> bool {
        if id.0.overflowed.load(Ordering::Relaxed) {
            self.omitted_pending -= 1;
            if outcome.needs_attention() {
                self.omitted += 1;
            }
            return true;
        }
        let Some(current) = self.entries.iter_mut().find(|entry| &entry.id == id) else {
            return false;
        };
        current.outcome = Some(outcome);
        if outcome != SaveOutcome::Cancelled {
            let target = current.target.clone();
            self.entries.retain(|entry| entry.id.number() >= id.number() || !target.same_field(&entry.target));
        }
        true
    }
}

struct Shared {
    state: Mutex<State>,
    changes: watch::Sender<()>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish(&self, mut state: MutexGuard<'_, State>) {
        state.snapshot.revision += 1;
        drop(state);
        self.changes.send_replace(());
    }
}

#[derive(Clone)]
pub struct SaveIssues(Arc<Shared>);

impl Default for SaveIssues {
    fn default() -> Self {
        Self(Arc::new(Shared {
            state: Mutex::default(),
            changes: watch::channel(()).0,
        }))
    }
}

impl SaveIssues {
    pub const LIMIT: usize = 64;

    pub fn window(&self) -> SaveWindow {
        let mut state = self.0.lock();
        state.window += 1;
        SaveWindow { issues: self.clone(), generation: state.window }
    }

    pub fn snapshot(&self) -> SaveSnapshot {
        self.0.lock().snapshot.clone()
    }

    pub fn subscribe(&self) -> (SaveSnapshot, SaveChanges) {
        let changes = self.0.changes.subscribe();
        let snapshot = self.snapshot();
        let subscription = SaveChanges {
            shared: Arc::downgrade(&self.0),
            seen: snapshot.revision,
            changes,
        };
        (snapshot, subscription)
    }

    pub fn acknowledge(&self, id: &SaveId) -> bool {
        let mut state = self.0.lock();
        let entries = &mut state.snapshot.entries;
        let Some(index) = entries.iter().position(|entry| &entry.id == id && entry.outcome.is_some()) else {
            return false;
        };
        entries.remove(index);
        self.0.publish(state);
        true
    }
}

#[must_use]
pub struct SaveChanges {
    shared: Weak<Shared>,
    seen: u64,
    changes: watch::Receiver<()>,
}

impl SaveChanges {
    pub async fn changed(&mut self) -> Option<SaveSnapshot> {
        loop {
            self.changes.changed().await.ok()?;
            let shared = self.shared.upgrade()?;
            let state = shared.lock();
            if state.snapshot.revision != self.seen {
                self.seen = state.snapshot.revision;
                return Some(state.snapshot.clone());
            }
        }
    }
}

#[derive(Clone)]
pub struct SaveWindow {
    issues: SaveIssues,
    generation: u64,
}

impl SaveWindow {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn begin(&self, target: SaveTarget) -> SaveRequest {
        let shared = &self.issues.0;
        let mut state = shared.lock();
        state.number += 1;
        let id = SaveId(Arc::new(Order {
            window: self.generation,
            number: state.number,
            overflowed: AtomicBool::new(false),
        }));
        state.snapshot.make_room();
        state.snapshot.entries.push(SaveIssue { id: id.clone(), target, outcome: None });
        shared.publish(state);
        SaveRequest { issues: Some(self.issues.clone()), id }
    }
}

#[must_use]
pub struct SaveRequest {
    issues: Option<SaveIssues>,
    id: SaveId,
}

impl SaveRequest {
    pub fn id(&self) -> SaveId {
        self.id.clone()
    }

    pub fn finish(mut self, outcome: SaveOutcome) {
        self.complete(outcome);
    }

    fn complete(&mut self, outcome: SaveOutcome) {
        if let Some(issues) = self.issues.take() {
            let mut state = issues.0.lock();
            if state.snapshot.finish(&self.id, outcome) {
                issues.0.publish(state);
            }
        }
    }
}

impl Drop for SaveRequest {
    fn drop(&mut self) {
        self.complete(SaveOutcome::Unknown);
    }
}
