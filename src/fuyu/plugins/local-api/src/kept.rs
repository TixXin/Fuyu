use std::collections::VecDeque;

use serde_json::{Map, Value, json};

use crate::activities::parse_patch;
use crate::types::Runtime;

const SEEN_MAX: usize = 128;

#[derive(Debug, Clone, Default)]
pub struct Seen(VecDeque<u64>);

impl Seen {
    pub fn first_time(&mut self, request_id: u64) -> bool {
        if self.0.contains(&request_id) {
            return false;
        }
        if self.0.len() >= SEEN_MAX {
            self.0.pop_front();
        }
        self.0.push_back(request_id);
        true
    }
}

fn fields_of(value: &Value) -> Map<String, Value> {
    let mut fields = value.as_object().cloned().unwrap_or_default();
    fields.remove("id");
    fields.remove("updatedAt");
    fields.retain(|_, value| !value.is_null());
    fields
}

impl Runtime {
    pub(crate) fn keep(&self) -> Option<Value> {
        let activities = self.activities.list();
        let agents: Vec<Value> = self
            .external_agents
            .list(0)
            .into_iter()
            .map(|status| json!({ "source": status.source, "at": status.updated_ms, "status": status }))
            .collect();
        if activities.is_empty() && agents.is_empty() {
            return None;
        }
        Some(json!({ "activities": activities, "agents": agents }))
    }

    pub(crate) fn take_back(&mut self, kept: &Value) {
        for activity in kept["activities"].as_array().into_iter().flatten() {
            let id = activity["id"].as_str().unwrap_or_default();
            let at = activity["updatedAt"].as_u64().unwrap_or(0);
            if let Ok(patch) = parse_patch(&Value::Object(fields_of(activity))) {
                let _ = self.activities.put(id, patch, at);
            }
        }
        for agent in kept["agents"].as_array().into_iter().flatten() {
            let mut fields = fields_of(&agent["status"]);
            fields.insert("source".into(), agent["source"].clone());
            let name = fields.get("name").and_then(Value::as_str).unwrap_or_default().to_owned();
            let at = agent["at"].as_u64().unwrap_or(0);
            let _ = self.external_agents.report(&Value::Object(fields), &name, at);
        }
    }
}
