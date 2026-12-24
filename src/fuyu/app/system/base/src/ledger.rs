use std::sync::{Mutex, PoisonError};

use serde_json::Value;

use crate::Result;

pub trait Ledger: Send + Sync {
    fn owed(&self, plugin: &str, what: &str) -> Option<Value>;

    fn owe(&self, plugin: &str, what: &str, until_off: bool, how: Value) -> Result<()>;

    fn settle(&self, plugin: &str, what: &str) -> Result<()>;
}

type Row = (String, String, bool, Value);

#[derive(Default)]
pub struct InMemory(Mutex<Vec<Row>>);

impl InMemory {
    fn change<T>(&self, change: impl FnOnce(&mut Vec<Row>) -> T) -> T {
        change(&mut self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    pub fn rows(&self) -> Vec<Row> {
        self.change(|rows| rows.clone())
    }
}

impl Ledger for InMemory {
    fn owed(&self, plugin: &str, what: &str) -> Option<Value> {
        let mut rows = self.rows().into_iter();
        let found = rows.find(|row| row.0 == plugin && row.1 == what);
        found.map(|row| row.3)
    }

    fn owe(&self, plugin: &str, what: &str, until_off: bool, how: Value) -> Result<()> {
        self.settle(plugin, what)?;
        self.change(|rows| rows.push((plugin.into(), what.into(), until_off, how)));
        Ok(())
    }

    fn settle(&self, plugin: &str, what: &str) -> Result<()> {
        self.change(|rows| rows.retain(|row| !(row.0 == plugin && row.1 == what)));
        Ok(())
    }
}
