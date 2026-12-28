//! `sockets/v1`: who listens on this computer.

use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use fuyu_api::{BoxFuture, Caller, Failure, service};
use serde::{Deserialize, Serialize};

/// One program listening for TCP connections.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[non_exhaustive]
pub struct Listener {
    /// Its process number.
    pub pid: u32,
    /// The local IPv4 address it listens on, such as `127.0.0.1` or `0.0.0.0`.
    pub address: String,
}

impl Listener {
    pub const fn new(pid: u32, address: String) -> Self {
        Self { pid, address }
    }
}

/// One local TCP address and port a process listens on.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub struct Listening {
    /// The local IPv4 or IPv6 address, such as `127.0.0.1`, `0.0.0.0`, `::1` or `::`.
    pub address: String,
    /// The local TCP port.
    pub port: u16,
}

impl Listening {
    pub const fn new(address: String, port: u16) -> Self {
        Self { address, port }
    }
}

service! {
    /// Which programs on this computer are listening.
    pub trait Sockets as SocketsV1 = "sockets/v1" {
        /// Who listens for TCP connections on this IPv4 port; an empty list when nobody does.
        /// Fails with `unsupported` where the system is not asked yet, which is everywhere but
        /// Windows.
        async fn listeners(u16) -> Vec<Listener>;
        /// The local TCP addresses and ports this process (`pid`) listens on, both IPv4 and IPv6,
        /// sorted and without duplicates; an empty list when it is not running, listens on none,
        /// or belongs to another user on macOS. Fails with `unsupported` outside Windows and
        /// macOS.
        async fn listening_of(u32) -> Vec<Listening>;
    }
}

/// Listening programs for plugin tests.
#[derive(Debug, Default)]
pub struct FakeSockets {
    listening: Mutex<BTreeMap<u16, Vec<Listener>>>,
    of: Mutex<BTreeMap<u32, Vec<Listening>>>,
}

impl FakeSockets {
    /// Say who listens on a port from here on.
    pub fn set(&self, port: u16, listeners: Vec<Listener>) {
        lock(&self.listening).insert(port, listeners);
    }

    /// Say what [`Sockets::listening_of`] answers for a process from here on. It is kept apart
    /// from [`FakeSockets::set`].
    pub fn set_of(&self, pid: u32, listening: Vec<Listening>) {
        lock(&self.of).insert(pid, listening);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Sockets for FakeSockets {
    fn listeners(&self, _caller: Caller, port: u16) -> BoxFuture<'_, Result<Vec<Listener>, Failure>> {
        let listeners = lock(&self.listening).get(&port).cloned().unwrap_or_default();
        Box::pin(async move { Ok(listeners) })
    }

    fn listening_of(&self, _caller: Caller, pid: u32) -> BoxFuture<'_, Result<Vec<Listening>, Failure>> {
        let found = lock(&self.of).get(&pid).cloned().unwrap_or_default();
        Box::pin(async move { Ok(found) })
    }
}
