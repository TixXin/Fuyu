use std::sync::Arc;

use serde::Serialize;

use crate::events::{EventSink, Target};

use super::{
    adapter_macos::{self as adapter, Change},
    state::current_unix_millis,
    MEDIA_CHANGED_HOST_EVENT, MEDIA_SESSION_CHANGED_EVENT,
};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionChange {
    kind: &'static str,
    at: i64,
    session_id: Option<String>,
}

pub fn start(events: &Arc<dyn EventSink>) -> Result<(), String> {
    let events = Arc::clone(events);
    adapter::start(move |change| {
        let kind = match change {
            Change::Track => "track",
            Change::Playback | Change::Artwork | Change::Position | Change::Other => "playback",
        };
        let change = SessionChange {
            kind,
            at: current_unix_millis(),
            session_id: None,
        };
        if let Ok(data) = serde_json::to_value(&change) {
            events.send(Target::PluginHost, MEDIA_CHANGED_HOST_EVENT, data.clone());
            events.send(Target::Everywhere, MEDIA_SESSION_CHANGED_EVENT, data);
        }
    })
}

pub fn stop() {
    adapter::stop();
}

pub fn running() -> bool {
    adapter::running()
}
