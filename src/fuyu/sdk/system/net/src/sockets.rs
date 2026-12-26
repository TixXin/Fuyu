//! `sockets/v1`: who listens on this computer.

use std::{
    collections::BTreeMap,
    sync::{Mutex, PoisonError},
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

service! {
    /// Which programs on this computer are listening.
    pub trait Sockets as SocketsV1 = "sockets/v1" {
        /// Who listens for TCP connections on this IPv4 port; an empty list when nobody does.
        /// Fails with `unsupported` where the system is not asked yet, which is everywhere but
        /// Windows.
        async fn listeners(u16) -> Vec<Listener>;
    }
}

/// Listening programs for plugin tests.
#[derive(Debug, Default)]
pub struct FakeSockets {
    listening: Mutex<BTreeMap<u16, Vec<Listener>>>,
}

impl FakeSockets {
    /// Say who listens on a port from here on.
    pub fn set(&self, port: u16, listeners: Vec<Listener>) {
        self.lock().insert(port, listeners);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, BTreeMap<u16, Vec<Listener>>> {
        self.listening.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl Sockets for FakeSockets {
    fn listeners(&self, _caller: Caller, port: u16) -> BoxFuture<'_, Result<Vec<Listener>, Failure>> {
        let listeners = self.lock().get(&port).cloned().unwrap_or_default();
        Box::pin(async move { Ok(listeners) })
    }
}
