use std::sync::{Mutex, MutexGuard, PoisonError};

use fuyu_api::{BoxFuture, Caller, Failure};

use super::{Offer, Page, SyncData, Written};

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

#[derive(Default)]
struct Heard {
    offers: Vec<Offer>,
    changes: Vec<Offer>,
    pages: Vec<Page>,
    written: Vec<Written>,
}

/// For tests of plugins that own synced data: it keeps what the plugin says.
///
/// Ask by sending the `asked` event.
#[derive(Default)]
pub struct FakeSyncData {
    heard: Mutex<Heard>,
}

impl FakeSyncData {
    fn heard(&self) -> MutexGuard<'_, Heard> {
        self.heard.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The stores said to have changed.
    pub fn changes(&self) -> Vec<Offer> {
        self.heard().changes.clone()
    }

    /// The stores offered so far.
    pub fn offers(&self) -> Vec<Offer> {
        self.heard().offers.clone()
    }

    /// The pages given so far.
    pub fn pages(&self) -> Vec<Page> {
        self.heard().pages.clone()
    }

    /// The writes reported so far.
    pub fn written(&self) -> Vec<Written> {
        self.heard().written.clone()
    }
}

fn done<'a, T: Send + 'a>(value: T) -> Reply<'a, T> {
    Box::pin(std::future::ready(Ok(value)))
}

impl SyncData for FakeSyncData {
    fn offer(&self, _caller: Caller, request: Offer) -> Reply<'_, bool> {
        self.heard().offers.push(request);
        done(true)
    }

    fn changed(&self, _caller: Caller, request: Offer) -> Reply<'_, bool> {
        self.heard().changes.push(request);
        done(true)
    }

    fn give(&self, _caller: Caller, request: Page) -> Reply<'_, bool> {
        self.heard().pages.push(request);
        done(true)
    }

    fn wrote(&self, _caller: Caller, request: Written) -> Reply<'_, bool> {
        self.heard().written.push(request);
        done(true)
    }
}
