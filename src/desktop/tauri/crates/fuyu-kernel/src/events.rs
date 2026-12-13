use std::sync::{Arc, Mutex, PoisonError};

use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Target {
    Window(&'static str),
    Everywhere,
    PluginHost,
}

pub trait EventSink: Send + Sync {
    fn send(&self, target: Target, name: &str, payload: Value);
}

#[derive(Clone, Default)]
pub struct RecordedEvents(Arc<Mutex<Vec<(Target, String, Value)>>>);

impl RecordedEvents {
    pub fn take(&self) -> Vec<(Target, String, Value)> {
        std::mem::take(&mut *self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }
}

impl EventSink for RecordedEvents {
    fn send(&self, target: Target, name: &str, payload: Value) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((target, name.to_owned(), payload));
    }
}
