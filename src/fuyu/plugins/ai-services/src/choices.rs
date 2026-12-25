use std::collections::BTreeMap;

use fuyu_contracts_ai::ai::Choice;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::profiles::Profile;
use crate::providers::{CUSTOM, FALLBACK, NEW_INSTALL, find, is_engine_id};

const MAX_MARKS: usize = 64;
const MAX_MARK: usize = 300;
const MAX_OVERRIDE: usize = 100;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Effort {
    #[default]
    Default,
    None,
    Low,
    Medium,
    High,
}

impl Effort {
    pub const ALL: [Self; 5] = [Self::Default, Self::None, Self::Low, Self::Medium, Self::High];

    pub fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::None => "none",
            Self::Low => "low",
            Self::Medium => "medium",
            Self::High => "high",
        }
    }

    pub fn read(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|effort| effort.name() == name)
    }

    pub fn sent(self) -> Option<&'static str> {
        (self != Self::Default).then(|| self.name())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Purpose {
    Translate,
    Ask,
    Vision,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Other {
    pub provider: String,
    pub model: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Others {
    pub translate: Option<Other>,
    pub ask: Option<Other>,
    pub vision: Option<Other>,
}

impl Others {
    pub fn of(&self, purpose: Purpose) -> Option<&Other> {
        match purpose {
            Purpose::Translate => self.translate.as_ref(),
            Purpose::Ask => self.ask.as_ref(),
            Purpose::Vision => self.vision.as_ref(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Choices {
    pub provider: String,
    pub models: BTreeMap<String, String>,
    pub custom_base_url: String,
    pub image_models: Vec<String>,
    pub efforts: Vec<(String, Effort)>,
    pub overrides: Others,
    pub custom_profiles: Vec<Profile>,
    pub active_profile: Option<String>,
    pub disabled: Vec<String>,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            provider: NEW_INSTALL.to_owned(),
            models: BTreeMap::new(),
            custom_base_url: String::new(),
            image_models: Vec::new(),
            efforts: Vec::new(),
            overrides: Others::default(),
            custom_profiles: Vec::new(),
            active_profile: None,
            disabled: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pick {
    pub engine: String,
    pub model: Option<String>,
    pub effort: Effort,
    pub images: bool,
}

pub fn mark(provider: &str, model: &str) -> String {
    format!("{provider}:{}", model.trim())
}

pub fn read_mark(mark: &str) -> Option<(&str, &str)> {
    mark.split_once(':').filter(|(provider, _)| !provider.is_empty())
}

fn keep_last<T>(list: &mut Vec<T>) {
    let over = list.len().saturating_sub(MAX_MARKS);
    list.drain(..over);
}

impl Choices {
    pub fn model(&self, provider: &str) -> &str {
        self.models.get(provider).map_or("", |model| model.trim())
    }

    pub fn set_model(&mut self, provider: &str, model: &str) {
        self.models.insert(provider.to_owned(), model.trim().to_owned());
        self.sync_profile();
    }

    pub fn sees_images(&self, provider: &str, model: &str) -> bool {
        self.image_models.contains(&mark(provider, model))
    }

    pub fn mark_images(&mut self, provider: &str, model: &str, images: bool) {
        let mark = mark(provider, model);
        self.image_models.retain(|known| *known != mark);
        if images {
            self.image_models.push(mark);
            keep_last(&mut self.image_models);
        }
    }

    pub fn effort(&self, provider: &str, model: &str) -> Effort {
        let mark = mark(provider, model);
        self.efforts.iter().find(|(known, _)| *known == mark).map_or(Effort::Default, |(_, effort)| *effort)
    }

    pub fn set_effort(&mut self, provider: &str, model: &str, effort: Effort) {
        let mark = mark(provider, model);
        self.efforts.retain(|(known, _)| *known != mark);
        if effort != Effort::Default {
            self.efforts.push((mark, effort));
            keep_last(&mut self.efforts);
        }
    }

    pub fn choose(&mut self, provider: &str) {
        provider.clone_into(&mut self.provider);
        self.disabled.retain(|known| known != provider);
        if provider != CUSTOM {
            self.active_profile = None;
        }
    }

    pub fn pick(&self, purpose: Purpose, choice: Option<&Choice>) -> Pick {
        let named = choice.map(|choice| choice.engine.trim()).filter(|engine| !engine.is_empty());
        let other = if named.is_some() { None } else { self.overrides.of(purpose) };
        let engine = named.or(other.map(|other| other.provider.as_str())).unwrap_or(&self.provider);
        let filled = |model: &&str| !model.is_empty();
        let model = choice
            .and_then(|choice| choice.model.as_deref())
            .map(str::trim)
            .filter(filled)
            .or(other.map(|other| other.model.trim()).filter(filled))
            .or(Some(self.model(engine)).filter(filled));
        Pick {
            engine: engine.to_owned(),
            model: model.map(str::to_owned),
            effort: self.effort(engine, model.unwrap_or_default()),
            images: self.sees_images(engine, model.unwrap_or_default()),
        }
    }

    pub fn tidy(&mut self) {
        if !is_engine_id(&self.provider) {
            FALLBACK.clone_into(&mut self.provider);
        }
        self.models.retain(|provider, _| is_engine_id(provider));
        let mut seen = Vec::new();
        self.image_models.retain(|mark| {
            let fits = mark.contains(':') && mark.chars().count() <= MAX_MARK && !seen.contains(mark);
            seen.push(mark.clone());
            fits
        });
        keep_last(&mut self.image_models);
        self.efforts.retain(|(mark, effort)| mark.contains(':') && mark.chars().count() <= MAX_MARK && *effort != Effort::Default);
        keep_last(&mut self.efforts);
        tidy_other(&mut self.overrides.translate, true);
        tidy_other(&mut self.overrides.ask, false);
        tidy_other(&mut self.overrides.vision, false);
        crate::profiles::tidy(&mut self.custom_profiles);
        let enabled = |id: &String| self.custom_profiles.iter().any(|profile| profile.id == *id && profile.enabled);
        self.active_profile = self.active_profile.take().filter(enabled);
        let mut disabled = Vec::new();
        for id in std::mem::take(&mut self.disabled) {
            if is_engine_id(&id) && id != self.provider && !disabled.contains(&id) {
                disabled.push(id);
            }
        }
        self.disabled = disabled;
    }

    pub fn from_old(raw: &str) -> Self {
        let Ok(old @ Value::Object(_)) = serde_json::from_str::<Value>(raw.trim_start_matches('\u{feff}')) else { return Self::default() };
        let text = |value: &Value| value.as_str().map(|text| text.trim().to_owned()).unwrap_or_default();
        let fields = |value: &Value| value.as_object().cloned().unwrap_or_default();
        let list = |value: &Value| value.as_array().cloned().unwrap_or_default();
        let other = |value: &Value| value.is_object().then(|| Other { provider: text(&value["provider"]), model: text(&value["model"]) });
        let effort = |value: &Value| value.as_str().and_then(|name| Effort::read(name.trim())).unwrap_or_default();
        let models: BTreeMap<String, String> =
            fields(&old["models"]).iter().filter(|(_, model)| model.is_string()).map(|(id, model)| (id.clone(), text(model))).collect();
        let mut choices = Self {
            provider: text(&old["provider"]),
            custom_base_url: text(&old["customBaseUrl"]),
            image_models: list(&old["imageModels"]).iter().filter_map(|mark| mark.as_str().map(str::to_owned)).collect(),
            efforts: fields(&old["reasoningEfforts"]).iter().map(|(mark, value)| (mark.clone(), effort(value))).collect(),
            overrides: Others {
                translate: other(&old["overrides"]["translate"]),
                ask: other(&old["overrides"]["ask"]),
                vision: other(&old["overrides"]["vision"]),
            },
            custom_profiles: list(&old["customProfiles"])
                .iter()
                .filter(|profile| profile.is_object())
                .map(|profile| Profile {
                    id: text(&profile["id"]),
                    name: text(&profile["name"]),
                    base_url: text(&profile["baseUrl"]),
                    model: text(&profile["model"]),
                    enabled: profile["enabled"] != Value::Bool(false),
                    images: profile["images"] == Value::Bool(true),
                    effort: effort(&profile["reasoningEffort"]),
                })
                .collect(),
            active_profile: old["activeCustomProfileId"].as_str().map(|id| id.trim().to_owned()),
            disabled: list(&old["disabledProviders"]).iter().map(text).collect(),
            models,
        };
        choices.tidy();
        if !old["reasoningEfforts"].is_object() {
            let provider = choices.provider.clone();
            let model = choices.model(&provider).to_owned();
            choices.set_effort(&provider, &model, effort(&old["reasoningEffort"]));
        }
        choices
    }
}

fn tidy_other(other: &mut Option<Other>, plugins: bool) {
    if let Some(chosen) = other {
        chosen.provider = chosen.provider.trim().to_owned();
        chosen.model = chosen.model.trim().chars().take(MAX_MARK).collect();
    }
    let fits = |chosen: &Other| {
        let known = if plugins { is_engine_id(&chosen.provider) } else { find(&chosen.provider).is_some() };
        known && chosen.provider.len() <= MAX_OVERRIDE
    };
    *other = other.take().filter(fits);
}
