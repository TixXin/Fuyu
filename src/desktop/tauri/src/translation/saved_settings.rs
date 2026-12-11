use plugin_base::host_service;
use serde::Serialize;
use serde_json::Value;
use std::collections::HashMap;
use std::path::Path;

use super::provider::{find_provider, DEFAULT_PROVIDER_ID};
use super::request::normalize_reasoning_effort;
use crate::user_error::UserError;

const STORAGE_KEY: &str = "fuyu-translation-settings";
const MAX_SETTINGS_BYTES: usize = 4 * 1024 * 1024;
const MAX_OVERRIDE_PROVIDER: usize = 100;
const MAX_OVERRIDE_MODEL: usize = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum AiPurpose {
    Translate,
    Ask,
    Vision,
}

impl AiPurpose {
    fn as_key(self) -> &'static str {
        match self {
            Self::Translate => "translate",
            Self::Ask => "ask",
            Self::Vision => "vision",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PurposeOverride {
    pub(super) provider: String,
    pub(super) model: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct SavedSettings {
    pub(super) provider: Option<String>,
    pub(super) models: HashMap<String, String>,
    pub(super) image_models: Vec<String>,
    pub(super) reasoning_efforts: HashMap<String, String>,
    pub(super) legacy_reasoning_effort: Option<String>,
    pub(super) overrides: HashMap<String, PurposeOverride>,
    pub(super) custom_base_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct HostChoice {
    pub(super) provider: String,
    pub(super) model: Option<String>,
    pub(super) reasoning_effort: Option<String>,
    pub(super) images: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "camelCase")]
pub(crate) struct DefaultEngine {
    pub(super) provider: String,
    pub(super) model: Option<String>,
}

pub(super) fn model_key(provider: &str, model: Option<&str>) -> String {
    format!("{provider}:{}", model.map(str::trim).unwrap_or(""))
}

impl SavedSettings {
    pub(super) fn parse_settings_file(text: &str) -> Self {
        if text.len() > MAX_SETTINGS_BYTES {
            return Self::default();
        }
        let Ok(file) = serde_json::from_str::<Value>(text) else {
            return Self::default();
        };
        let Some(raw) = file
            .get("keys")
            .and_then(|keys| keys.get(STORAGE_KEY))
            .and_then(Value::as_str)
        else {
            return Self::default();
        };
        Self::parse_translation_json(raw)
    }

    pub(super) fn parse_translation_json(raw: &str) -> Self {
        let Ok(Value::Object(map)) = serde_json::from_str::<Value>(raw) else {
            return Self::default();
        };
        let provider = map
            .get("provider")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        let models = map
            .get("models")
            .and_then(Value::as_object)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|(key, value)| {
                        let model = value.as_str()?.trim();
                        (!model.is_empty()).then(|| (key.clone(), model.to_owned()))
                    })
                    .collect()
            })
            .unwrap_or_default();
        let image_models = map
            .get("imageModels")
            .and_then(Value::as_array)
            .map(|entries| {
                entries
                    .iter()
                    .filter_map(|entry| entry.as_str().filter(|key| key.contains(':')).map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let (reasoning_efforts, legacy_reasoning_effort) = match map.get("reasoningEfforts") {
            Some(Value::Object(entries)) => {
                let efforts = entries
                    .iter()
                    .filter_map(|(key, value)| {
                        let effort = normalize_reasoning_effort(value.as_str())?;
                        Some((key.clone(), effort))
                    })
                    .collect();
                (efforts, None)
            }
            _ => (
                HashMap::new(),
                normalize_reasoning_effort(map.get("reasoningEffort").and_then(Value::as_str)),
            ),
        };
        let overrides = map
            .get("overrides")
            .and_then(Value::as_object)
            .map(|entries| {
                let mut parsed = HashMap::new();
                for purpose in [AiPurpose::Translate, AiPurpose::Ask, AiPurpose::Vision] {
                    let key = purpose.as_key();
                    let Some(entry) = entries.get(key).and_then(Value::as_object) else {
                        continue;
                    };
                    let Some(provider) = entry
                        .get("provider")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty() && value.chars().count() <= MAX_OVERRIDE_PROVIDER)
                    else {
                        continue;
                    };
                    if purpose != AiPurpose::Translate && find_provider(Some(provider)).is_err() {
                        continue;
                    }
                    let model = entry
                        .get("model")
                        .and_then(Value::as_str)
                        .map(str::trim)
                        .filter(|value| !value.is_empty())
                        .map(|value| value.chars().take(MAX_OVERRIDE_MODEL).collect::<String>());
                    parsed.insert(
                        key.to_owned(),
                        PurposeOverride {
                            provider: provider.to_owned(),
                            model,
                        },
                    );
                }
                parsed
            })
            .unwrap_or_default();
        let custom_base_url = map
            .get("customBaseUrl")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);
        Self {
            provider,
            models,
            image_models,
            reasoning_efforts,
            legacy_reasoning_effort,
            overrides,
            custom_base_url,
        }
    }

    pub(super) fn read_from_home(home: &Path) -> Self {
        let path = home.join(crate::settings_file::FILE_NAME);
        let Ok(text) = std::fs::read_to_string(path) else {
            return Self::default();
        };
        Self::parse_settings_file(&text)
    }

    pub(super) fn default_engine(&self) -> DefaultEngine {
        let provider = self.provider.as_deref().unwrap_or(DEFAULT_PROVIDER_ID).to_owned();
        let model = self.models.get(&provider).cloned();
        DefaultEngine { provider, model }
    }

    pub(super) fn can_see_images(&self, provider: &str, model: Option<&str>) -> bool {
        let key = model_key(provider, model);
        self.image_models.iter().any(|entry| entry == &key)
    }

    pub(super) fn reasoning_effort_for(&self, provider: &str, model: Option<&str>) -> Option<String> {
        let key = model_key(provider, model);
        if let Some(effort) = self.reasoning_efforts.get(&key) {
            return Some(effort.clone());
        }
        let legacy = self.legacy_reasoning_effort.as_deref()?;
        let saved_provider = self.provider.as_deref().unwrap_or(DEFAULT_PROVIDER_ID);
        let saved_model = self.models.get(saved_provider).map(String::as_str);
        (key == model_key(saved_provider, saved_model)).then(|| legacy.to_owned())
    }

    #[cfg_attr(not(test), allow(dead_code))]
    pub(super) fn resolve_for_host(&self, provider: Option<&str>, model: Option<&str>) -> HostChoice {
        self.resolve_for_host_purpose(AiPurpose::Ask, provider, model)
    }

    pub(super) fn resolve_for_host_purpose(&self, purpose: AiPurpose, provider: Option<&str>, model: Option<&str>) -> HostChoice {
        let explicit_provider = provider.map(str::trim).filter(|value| !value.is_empty());
        let explicit_model = model.map(str::trim).filter(|value| !value.is_empty());
        let (chosen_provider, chosen_model) = match explicit_provider {
            Some(provider) => (provider.to_owned(), explicit_model.map(str::to_owned)),
            None => {
                if let Some(ov) = self.overrides.get(purpose.as_key()) {
                    let chosen_model = explicit_model
                        .map(str::to_owned)
                        .or_else(|| ov.model.clone())
                        .or_else(|| self.models.get(&ov.provider).cloned());
                    (ov.provider.clone(), chosen_model)
                } else {
                    let provider = self.provider.as_deref().unwrap_or(DEFAULT_PROVIDER_ID).to_owned();
                    let model = explicit_model
                        .map(str::to_owned)
                        .or_else(|| self.models.get(&provider).cloned());
                    (provider, model)
                }
            }
        };
        let reasoning_effort = self.reasoning_effort_for(&chosen_provider, chosen_model.as_deref());
        let images = self.can_see_images(&chosen_provider, chosen_model.as_deref());
        HostChoice {
            provider: chosen_provider,
            model: chosen_model,
            reasoning_effort,
            images,
        }
    }
}

#[cfg(not(test))]
mod store {
    use super::SavedSettings;
    use crate::translation::APP;
    use tauri::Manager;

    pub(super) fn read() -> SavedSettings {
        APP.get()
            .and_then(|app| crate::home_dir::fuyu_home(app.path()).ok())
            .map(|home| SavedSettings::read_from_home(&home))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod store {
    use super::SavedSettings;
    use std::path::PathBuf;
    use std::sync::{Mutex, PoisonError};

    static TEST_HOME: Mutex<Option<PathBuf>> = Mutex::new(None);

    pub(super) fn read() -> SavedSettings {
        let home = TEST_HOME.lock().unwrap_or_else(PoisonError::into_inner).clone();
        home.map(|dir| SavedSettings::read_from_home(&dir)).unwrap_or_default()
    }

    pub(super) fn set_test_home(home: Option<PathBuf>) {
        *TEST_HOME.lock().unwrap_or_else(PoisonError::into_inner) = home;
    }
}

pub(super) fn read() -> SavedSettings {
    store::read()
}

#[cfg(test)]
pub(super) fn set_test_home(home: Option<std::path::PathBuf>) {
    store::set_test_home(home);
}

#[host_service("translator.defaultEngine")]
fn default_engine() -> Result<DefaultEngine, UserError> {
    Ok(read().default_engine())
}
