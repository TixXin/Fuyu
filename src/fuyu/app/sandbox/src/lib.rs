mod dying;
mod frame;
mod lane;
mod leftover;
mod node;
mod sandbox;
mod serve;

use std::{
    sync::{Mutex, MutexGuard, PoisonError},
    time::Duration,
};

pub use node::NodeUsage;
pub use sandbox::{Options, Sandbox};
pub use serve::{Reopen, Replayed, replay, serve};

pub(crate) const GRACE: Duration = Duration::from_secs(1);

pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
