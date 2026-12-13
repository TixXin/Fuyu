use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Target {
    Window(&'static str),
    Everywhere,
    PluginHost,
}

pub(crate) trait EventSink: Send + Sync {
    fn send(&self, target: Target, name: &str, payload: Value);
}

#[cfg(test)]
#[derive(Clone, Default)]
pub(crate) struct RecordedEvents(std::sync::Arc<std::sync::Mutex<Vec<(Target, String, Value)>>>);

#[cfg(test)]
impl RecordedEvents {
    pub(crate) fn take(&self) -> Vec<(Target, String, Value)> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

#[cfg(test)]
impl EventSink for RecordedEvents {
    fn send(&self, target: Target, name: &str, payload: Value) {
        self.0.lock().unwrap().push((target, name.to_owned(), payload));
    }
}
