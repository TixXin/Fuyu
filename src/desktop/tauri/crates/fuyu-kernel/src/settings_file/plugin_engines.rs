use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};

use super::newer_values::object;
use crate::{
    settings::TRANSLATION_SETTINGS_KEY,
    translation::provider::{find_provider, DEFAULT_PROVIDER_ID},
};

pub const PROVIDER: &str = "provider";
const MODELS: &str = "models";
const DISABLED: &str = "disabledProviders";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PluginEngines {
    #[serde(skip_serializing_if = "Option::is_none")]
    provider: Option<String>,
    #[serde(skip_serializing_if = "Map::is_empty")]
    models: Map<String, Value>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    disabled: Vec<String>,
}

fn from_plugin(engine: &str) -> bool {
    !engine.is_empty() && find_provider(Some(engine)).is_err()
}

fn engine_ids(value: Option<&Value>) -> Vec<String> {
    value.and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

impl PluginEngines {
    pub fn of(keys: &Map<String, Value>) -> Self {
        let Some(fields) = object(keys, TRANSLATION_SETTINGS_KEY) else { return Self::default() };
        let provider = fields.get(PROVIDER).and_then(Value::as_str).filter(|engine| from_plugin(engine)).map(str::to_owned);
        let models = fields.get(MODELS).and_then(Value::as_object).into_iter().flatten();
        let dropped = |engine: &String| from_plugin(engine) || (provider.is_some() && engine == DEFAULT_PROVIDER_ID);
        Self {
            models: models.filter(|(engine, _)| from_plugin(engine)).map(|(engine, model)| (engine.clone(), model.clone())).collect(),
            disabled: engine_ids(fields.get(DISABLED)).into_iter().filter(dropped).collect(),
            provider,
        }
    }

    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn still_in(&self, keys: &Map<String, Value>) -> Vec<String> {
        let fields = object(keys, TRANSLATION_SETTINGS_KEY).unwrap_or_default();
        let used = fields.get(PROVIDER).and_then(Value::as_str);
        let models = fields.get(MODELS).and_then(Value::as_object);
        let disabled = engine_ids(fields.get(DISABLED));
        let provider = self.provider.is_some() && used == self.provider.as_deref();
        let known = !self.models.is_empty() && self.models.keys().all(|engine| models.is_some_and(|models| models.contains_key(engine)));
        let off = !self.disabled.is_empty() && self.disabled.iter().all(|engine| Some(engine.as_str()) == used || disabled.contains(engine));
        [(PROVIDER, provider), (MODELS, known), (DISABLED, off)].into_iter().filter(|(_, there)| *there).map(|(name, _)| name.to_owned()).collect()
    }

    pub fn let_go(&mut self, names: &[String]) {
        for name in names {
            match name.as_str() {
                PROVIDER => self.provider = None,
                MODELS => self.models.clear(),
                _ => self.disabled.clear(),
            }
        }
    }

    pub fn put_into(&self, keys: &mut Map<String, Value>, changed_here: &dyn Fn(&str) -> bool) -> Vec<String> {
        let Some(mut fields) = object(keys, TRANSLATION_SETTINGS_KEY).filter(|fields| !fields.is_empty() && !self.is_empty()) else { return Vec::new() };
        let mut put_back = Vec::new();
        let fell_back = fields.get(PROVIDER).and_then(Value::as_str) == Some(DEFAULT_PROVIDER_ID);
        if let Some(provider) = self.provider.as_ref().filter(|_| fell_back && changed_here(PROVIDER)) {
            fields.insert(PROVIDER.into(), json!(provider));
            put_back.push(PROVIDER.to_owned());
        }
        let mut models = fields.get(MODELS).and_then(Value::as_object).cloned().unwrap_or_default();
        let known = models.len();
        for (engine, model) in &self.models {
            models.entry(engine.clone()).or_insert_with(|| model.clone());
        }
        if models.len() > known && changed_here(MODELS) {
            fields.insert(MODELS.into(), Value::Object(models));
            put_back.push(MODELS.to_owned());
        }
        let mut disabled = engine_ids(fields.get(DISABLED));
        let known = disabled.len();
        let used = fields.get(PROVIDER).and_then(Value::as_str);
        disabled.extend(self.disabled.iter().filter(|engine| Some(engine.as_str()) != used && !disabled.contains(engine)).cloned().collect::<Vec<_>>());
        if disabled.len() > known && changed_here(DISABLED) {
            fields.insert(DISABLED.into(), json!(disabled));
            put_back.push(DISABLED.to_owned());
        }
        if !put_back.is_empty() {
            keys.insert(TRANSLATION_SETTINGS_KEY.into(), Value::String(Value::Object(fields).to_string()));
        }
        put_back
    }
}
