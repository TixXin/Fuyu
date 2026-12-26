use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Announce, Lan};

/// A network for plugin tests that remembers what was announced. A test tells the addresses itself
/// with [`LanV1::here`](super::LanV1::here).
#[derive(Default)]
pub struct FakeLan(Mutex<(Option<Announce>, usize)>);

impl FakeLan {
    /// What is announced right now.
    pub fn announced(&self) -> Option<Announce> {
        self.lock().0.clone()
    }

    /// How often something was announced.
    pub fn count(&self) -> usize {
        self.lock().1
    }

    fn lock(&self) -> MutexGuard<'_, (Option<Announce>, usize)> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Lan for FakeLan {
    fn announce(&self, _: Caller, announce: Announce) -> BoxFuture<'_, Result<(), Failure>> {
        let mut now = self.lock();
        *now = (Some(announce), now.1 + 1);
        Box::pin(async { Ok(()) })
    }

    fn quiet(&self, _: Caller, (): ()) -> BoxFuture<'_, Result<(), Failure>> {
        self.lock().0 = None;
        Box::pin(async { Ok(()) })
    }
}
