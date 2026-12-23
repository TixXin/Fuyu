use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::newer_values::{object, wrote_after, SETTINGS_KEY};
use crate::background::process_key;

pub const FIELD: &str = "newerTuckChoices";

const APPS: &str = "gameModeApps";
const ONLY_WHEN_FILLED: &str = "onlyWhenFilled";
const APP_SWITCH: &str = "appAutoTuck";
const SCENES_KEPT: &str = "tuckScenesKept";
const PUT_BACK_SWITCH: &str = "appsOff";
const PUT_BACK_SCENES: &str = "scenesKept";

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
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(super) put_back: Vec<String>,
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
            put_back: Vec::new(),
        };
        (kept != Self { exported_at: exported_at.to_owned(), ..Self::default() }).then_some(kept)
    }

    pub fn in_file(file: &Map<String, Value>) -> Option<Self> {
        serde_json::from_value(file.get(FIELD)?.clone()).ok()
    }

    pub fn exported_at(&self) -> &str {
        &self.exported_at
    }

    pub(super) fn waits(&self, file: &Map<String, Value>) -> bool {
        !self.put_back.is_empty() || wrote_after(&self.exported_at, file)
    }

    pub(super) fn waiting_for(self, put_back: Vec<String>) -> Self {
        Self { put_back, ..self }
    }

    fn still_in(&self, keys: &Map<String, Value>) -> Vec<String> {
        let now = Self::of(keys, "").unwrap_or_default();
        let filled = self.only_when_filled.iter().filter(|app| now.only_when_filled.contains(app)).cloned();
        let switch = (self.apps_off && now.apps_off).then(|| PUT_BACK_SWITCH.to_owned());
        let scenes = (!self.scenes_kept.is_empty() && !now.scenes_kept.is_empty()).then(|| PUT_BACK_SCENES.to_owned());
        filled.chain(switch).chain(scenes).collect()
    }

    pub(super) fn awaiting(&self, done: &[String], keys: &Map<String, Value>) -> Vec<String> {
        self.still_in(keys).into_iter().filter(|name| self.put_back.contains(name) || done.contains(name)).collect()
    }

    pub(super) fn settled(&self, keys: &Map<String, Value>) -> (Vec<String>, Vec<String>) {
        let still = self.still_in(keys);
        self.put_back.iter().cloned().partition(|name| still.contains(name))
    }

    pub(super) fn put_into(&self, keys: &mut Map<String, Value>) -> Vec<String> {
        let mut done = Vec::new();
        let Some(mut fields) = object(keys, SETTINGS_KEY).filter(|fields| !fields.is_empty()) else { return done };
        let again = |name: &str| self.put_back.iter().any(|lost| lost == name);
        let switch = fields.get(APP_SWITCH);
        if self.apps_off && switch.is_none_or(|on| again(PUT_BACK_SWITCH) && *on == json!(true)) {
            fields.insert(APP_SWITCH.into(), json!(false));
            done.push(PUT_BACK_SWITCH.to_owned());
        }
        for app in fields.get_mut(APPS).and_then(Value::as_array_mut).into_iter().flatten() {
            let Some(key) = key_of(app).filter(|key| self.only_when_filled.contains(key)) else { continue };
            let Some(app) = app.as_object_mut().filter(|app| !app.contains_key(ONLY_WHEN_FILLED)) else { continue };
            app.insert(ONLY_WHEN_FILLED.into(), json!(true));
            done.push(key);
        }
        let scenes = fields.get(SCENES_KEPT);
        if !self.scenes_kept.is_empty() && scenes.is_none_or(|kept| again(PUT_BACK_SCENES) && *kept == json!([])) {
            fields.insert(SCENES_KEPT.into(), json!(self.scenes_kept));
            done.push(PUT_BACK_SCENES.to_owned());
        }
        if !done.is_empty() {
            keys.insert(SETTINGS_KEY.into(), Value::String(Value::Object(fields).to_string()));
        }
        done
    }

    fn let_go(&mut self, gone: &[String]) {
        let is_gone = |name: &str| gone.iter().any(|gone| gone == name);
        self.apps_off &= !is_gone(PUT_BACK_SWITCH);
        if is_gone(PUT_BACK_SCENES) {
            self.scenes_kept.clear();
        }
        self.only_when_filled.retain(|app| !is_gone(app));
        self.put_back.retain(|name| !is_gone(name));
    }
}

pub(super) fn worth_telling(names: &[String]) -> bool {
    names.iter().any(|name| name != PUT_BACK_SCENES)
}

pub(super) fn let_go(file: &mut Map<String, Value>, seen: &Map<String, Value>, now: &Map<String, Value>) {
    let Some(mut kept) = TuckChoices::in_file(file).filter(|kept| !kept.put_back.is_empty()) else { return };
    let still = kept.still_in(now);
    let gone: Vec<String> = kept.still_in(seen).into_iter().filter(|name| !still.contains(name)).collect();
    if gone.is_empty() {
        return;
    }
    kept.let_go(&gone);
    if kept.put_back.is_empty() {
        file.remove(FIELD);
    } else {
        file.insert(FIELD.into(), json!(kept));
    }
}
