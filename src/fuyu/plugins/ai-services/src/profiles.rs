use serde::{Deserialize, Serialize};

use crate::address::{Address, MAX_ADDRESS};
use crate::choices::{Choices, Effort};
use crate::providers::{CUSTOM, MAX_MODEL};

pub const MAX_PROFILES: usize = 24;
const MAX_ID: usize = 64;
const MAX_NAME: usize = 80;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub base_url: String,
    pub model: String,
    pub enabled: bool,
    pub images: bool,
    pub effort: Effort,
}

impl Default for Profile {
    fn default() -> Self {
        Self {
            id: String::new(),
            name: String::new(),
            base_url: String::new(),
            model: String::new(),
            enabled: true,
            images: false,
            effort: Effort::Default,
        }
    }
}

fn first(text: &str, most: usize) -> String {
    text.trim().chars().take(most).collect()
}

pub fn tidy(profiles: &mut Vec<Profile>) {
    let mut kept: Vec<Profile> = Vec::new();
    for profile in std::mem::take(profiles) {
        let id = first(&profile.id, MAX_ID);
        if id.is_empty() || kept.iter().any(|known| known.id == id) || kept.len() == MAX_PROFILES {
            continue;
        }
        let base_url = first(&profile.base_url, MAX_ADDRESS);
        let model = first(&profile.model, MAX_MODEL);
        let name = first(&profile.name, MAX_NAME);
        let name = if name.is_empty() { suggest_name(&base_url, &model, &id) } else { name };
        kept.push(Profile { id, name, base_url, model, ..profile });
    }
    *profiles = kept;
}

pub fn suggest_name(address: &str, model: &str, fallback: &str) -> String {
    let model = model.trim();
    let host = Address::custom(address).map(|address| address.host).unwrap_or_default();
    let name = match (host.as_str(), model) {
        ("", "") => fallback.trim().to_owned(),
        ("", model) => model.to_owned(),
        (host, "") => host.to_owned(),
        (host, model) => format!("{host} · {model}"),
    };
    first(&name, MAX_NAME)
}

pub fn copy_name(name: &str, taken: &[Profile], suffix: &str) -> String {
    let free = |wanted: &str| !taken.iter().any(|profile| profile.name.trim().to_lowercase() == wanted.to_lowercase());
    let root = name.trim();
    let once = first(&format!("{root} ({suffix})"), MAX_NAME);
    if free(&once) {
        return once;
    }
    let numbered = (2..100).map(|number| first(&format!("{root} ({suffix} {number})"), MAX_NAME));
    numbered.into_iter().find(|name| free(name)).unwrap_or(once)
}

impl Choices {
    fn next_profile_id(&self) -> String {
        let taken = |id: &String| self.custom_profiles.iter().any(|profile| profile.id == *id);
        (1..).map(|number| format!("ai-{number}")).find(|id| !taken(id)).unwrap_or_default()
    }

    fn put_profile_to_use(&mut self, profile: &Profile) {
        self.choose(CUSTOM);
        self.custom_base_url.clone_from(&profile.base_url);
        self.models.insert(CUSTOM.to_owned(), profile.model.clone());
        self.active_profile = Some(profile.id.clone());
        self.mark_images(CUSTOM, &profile.model, profile.images);
        self.set_effort(CUSTOM, &profile.model, profile.effort);
    }

    pub fn can_save_profile(&self) -> bool {
        let filled = !self.custom_base_url.trim().is_empty() || !self.model(CUSTOM).is_empty();
        self.provider == CUSTOM && self.custom_profiles.len() < MAX_PROFILES && filled
    }

    pub fn save_profile(&mut self, name: &str, fallback: &str) {
        if !self.can_save_profile() {
            return;
        }
        let model = first(self.model(CUSTOM), MAX_MODEL);
        let base_url = first(&self.custom_base_url, MAX_ADDRESS);
        let name = first(name, MAX_NAME);
        let profile = Profile {
            id: self.next_profile_id(),
            name: if name.is_empty() { suggest_name(&base_url, &model, fallback) } else { name },
            enabled: true,
            images: self.sees_images(CUSTOM, &model),
            effort: self.effort(CUSTOM, &model),
            base_url,
            model,
        };
        self.active_profile = Some(profile.id.clone());
        self.custom_profiles.push(profile);
    }

    pub fn use_profile(&mut self, id: &str) {
        if let Some(profile) = self.custom_profiles.iter().find(|profile| profile.id == id && profile.enabled).cloned() {
            self.put_profile_to_use(&profile);
        }
    }

    pub fn copy_profile(&mut self, id: &str, suffix: &str) {
        let Some(at) = self.custom_profiles.iter().position(|profile| profile.id == id) else { return };
        if self.custom_profiles.len() >= MAX_PROFILES {
            return;
        }
        let source = &self.custom_profiles[at];
        let copy = Profile {
            id: self.next_profile_id(),
            name: copy_name(&source.name, &self.custom_profiles, suffix),
            enabled: true,
            ..source.clone()
        };
        self.custom_profiles.insert(at + 1, copy.clone());
        self.put_profile_to_use(&copy);
    }

    pub fn enable_profile(&mut self, id: &str, enabled: bool) {
        let Some(profile) = self.custom_profiles.iter_mut().find(|profile| profile.id == id) else { return };
        profile.enabled = enabled;
        if !enabled && self.active_profile.as_deref() == Some(id) {
            match self.custom_profiles.iter().find(|profile| profile.enabled).cloned() {
                Some(profile) => self.put_profile_to_use(&profile),
                None => self.active_profile = None,
            }
        }
    }

    pub fn remove_profile(&mut self, id: &str) {
        self.custom_profiles.retain(|profile| profile.id != id);
        if self.active_profile.as_deref() == Some(id) {
            self.active_profile = None;
        }
    }

    pub fn sync_profile(&mut self) {
        let Some(id) = self.active_profile.clone().filter(|_| self.provider == CUSTOM) else { return };
        let model = first(self.model(CUSTOM), MAX_MODEL);
        let base_url = first(&self.custom_base_url, MAX_ADDRESS);
        let (images, effort) = (self.sees_images(CUSTOM, &model), self.effort(CUSTOM, &model));
        if let Some(profile) = self.custom_profiles.iter_mut().find(|profile| profile.id == id) {
            *profile = Profile { base_url, model, images, effort, ..profile.clone() };
        }
    }

    pub fn is_enabled(&self, provider: &str) -> bool {
        !self.disabled.iter().any(|known| known == provider)
    }

    pub fn enable_provider(&mut self, provider: &str, enabled: bool, all: &[String]) {
        if enabled {
            self.disabled.retain(|known| known != provider);
            return;
        }
        if !self.is_enabled(provider) {
            return;
        }
        let left = all.iter().find(|id| id.as_str() != provider && self.is_enabled(id)).cloned();
        let Some(left) = left else { return };
        if self.provider == provider {
            self.choose(&left);
        }
        self.disabled.push(provider.to_owned());
    }
}
