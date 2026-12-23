use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::newer_values::{object, wrote_after, SETTINGS_KEY};
use crate::background::process_key;

pub const FIELD: &str = "newerTuckChoices";

const APPS: &str = "gameModeApps";
const ONLY_WHEN_FILLED: &str = "onlyWhenFilled";
const APP_SWITCH: &str = "appAutoTuck";
const SCENES_KEPT: &str = "tuckScenesKept";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct TuckChoices {
    exported_at: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    only_when_filled: Vec<String>,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    apps_off: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    scenes_kept: Vec<Value>,
}

fn key_of(app: &Value) -> Option<String> {
    app.get("process").and_then(Value::as_str).map(process_key).filter(|key| !key.is_empty())
}

impl TuckChoices {
    pub fn of(keys: &Map<String, Value>, exported_at: &str) -> Option<Self> {
        let fields = object(keys, SETTINGS_KEY)?;
        let listed = |name: &str| fields.get(name).and_then(Value::as_array).into_iter().flatten();
        let kept = Self {
            exported_at: exported_at.to_owned(),
            only_when_filled: listed(APPS).filter(|app| app.get(ONLY_WHEN_FILLED) == Some(&json!(true))).filter_map(key_of).collect(),
            apps_off: fields.get(APP_SWITCH) == Some(&json!(false)),
            scenes_kept: listed(SCENES_KEPT).cloned().collect(),
        };
        (kept != Self { exported_at: exported_at.to_owned(), ..Self::default() }).then_some(kept)
    }

    pub fn in_file(file: &Map<String, Value>) -> Option<Self> {
        serde_json::from_value(file.get(FIELD)?.clone()).ok()
    }

    pub fn older_wrote_since(&self, file: &Map<String, Value>) -> bool {
        wrote_after(&self.exported_at, file)
    }

    pub fn now(&self, keys: &Map<String, Value>) -> Option<Self> {
        Self::of(keys, &self.exported_at)
    }

    pub fn put_into(&self, keys: &mut Map<String, Value>) -> bool {
        let Some(mut fields) = object(keys, SETTINGS_KEY).filter(|fields| !fields.is_empty()) else { return false };
        let mut put_back = false;
        if self.apps_off && !fields.contains_key(APP_SWITCH) {
            fields.insert(APP_SWITCH.into(), json!(false));
            put_back = true;
        }
        for app in fields.get_mut(APPS).and_then(Value::as_array_mut).into_iter().flatten() {
            let chosen = key_of(app).is_some_and(|key| self.only_when_filled.contains(&key));
            let Some(app) = app.as_object_mut().filter(|app| chosen && !app.contains_key(ONLY_WHEN_FILLED)) else { continue };
            app.insert(ONLY_WHEN_FILLED.into(), json!(true));
            put_back = true;
        }
        if !self.scenes_kept.is_empty() && !fields.contains_key(SCENES_KEPT) {
            fields.insert(SCENES_KEPT.into(), json!(self.scenes_kept));
        }
        keys.insert(SETTINGS_KEY.into(), Value::String(Value::Object(fields).to_string()));
        put_back
    }
}
