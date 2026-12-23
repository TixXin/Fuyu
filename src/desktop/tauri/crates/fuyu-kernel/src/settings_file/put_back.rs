use serde::{Deserialize, Serialize};

use super::plugin_engines::PROVIDER;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct PutBack {
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub no_screenshot_history: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub title_only: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub presets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub widgets: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_fullscreen_apps: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub plugin_engines: Vec<String>,
    #[serde(skip)]
    pub tuck_choices: bool,
}

impl PutBack {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    pub fn translation_engine(&self) -> bool {
        self.plugin_engines.iter().any(|name| name == PROVIDER)
    }

    fn pick(&self, other: &Self, shared: bool) -> Self {
        let list = |mine: &[String], theirs: &[String]| mine.iter().filter(|item| theirs.contains(item) == shared).cloned().collect();
        Self {
            no_screenshot_history: self.no_screenshot_history && other.no_screenshot_history == shared,
            title_only: self.title_only && other.title_only == shared,
            presets: list(&self.presets, &other.presets),
            widgets: list(&self.widgets, &other.widgets),
            not_fullscreen_apps: list(&self.not_fullscreen_apps, &other.not_fullscreen_apps),
            plugin_engines: list(&self.plugin_engines, &other.plugin_engines),
            tuck_choices: self.tuck_choices && other.tuck_choices == shared,
        }
    }

    pub(super) fn also_in(&self, other: &Self) -> Self {
        self.pick(other, true)
    }

    pub(super) fn not_in(&self, other: &Self) -> Self {
        self.pick(other, false)
    }

    pub(super) fn and(&self, other: &Self) -> Self {
        let more = other.not_in(self);
        let list = |mine: &[String], added: Vec<String>| mine.iter().cloned().chain(added).collect();
        Self {
            no_screenshot_history: self.no_screenshot_history || other.no_screenshot_history,
            title_only: self.title_only || other.title_only,
            presets: list(&self.presets, more.presets),
            widgets: list(&self.widgets, more.widgets),
            not_fullscreen_apps: list(&self.not_fullscreen_apps, more.not_fullscreen_apps),
            plugin_engines: list(&self.plugin_engines, more.plugin_engines),
            tuck_choices: self.tuck_choices || other.tuck_choices,
        }
    }
}
