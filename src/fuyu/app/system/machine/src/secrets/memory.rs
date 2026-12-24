use std::{
    collections::BTreeMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use app_system_base::{Error, Result};

use super::{Vault, chunk};

type Held = BTreeMap<(String, String), String>;

pub struct MemoryVault {
    held: Mutex<Held>,
    room: usize,
    lists: bool,
}

impl Default for MemoryVault {
    fn default() -> Self {
        Self::new(2560, true)
    }
}

impl MemoryVault {
    pub fn new(room: usize, lists: bool) -> Self {
        Self {
            held: Mutex::default(),
            room,
            lists,
        }
    }

    pub fn entries(&self) -> Vec<(String, String)> {
        self.lock().keys().cloned().collect()
    }

    fn lock(&self) -> MutexGuard<'_, Held> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn key(service: &str, account: &str) -> (String, String) {
    (service.to_owned(), account.to_owned())
}

impl Vault for MemoryVault {
    fn room(&self) -> usize {
        self.room
    }

    fn read(&self, service: &str, account: &str) -> Result<Option<String>> {
        Ok(self.lock().get(&key(service, account)).cloned())
    }

    fn write(&self, service: &str, account: &str, value: &str) -> Result<()> {
        if chunk::size(value) > self.room {
            return Err(Error::failed("the entry is too long"));
        }
        self.lock().insert(key(service, account), value.to_owned());
        Ok(())
    }

    fn delete(&self, service: &str, account: &str) -> Result<()> {
        self.lock().remove(&key(service, account));
        Ok(())
    }

    fn accounts(&self, service: &str) -> Result<Option<Vec<String>>> {
        Ok(self.lists.then(|| {
            self.lock()
                .keys()
                .filter(|(held, _)| held == service)
                .map(|(_, account)| account.clone())
                .collect()
        }))
    }
}
