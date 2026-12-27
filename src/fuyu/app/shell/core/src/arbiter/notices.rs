use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{attention::Demotion, desk::Wishes};

pub const NOTICES: &str = "notices";
pub const DEMOTIONS: &str = "notice_demotions";
pub type Demotions = BTreeMap<String, Demotion>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Line,
    #[default]
    Banner,
    Panel,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Route {
    pub mode: Option<Mode>,
    pub glow: bool,
    pub tint: bool,
    pub flash: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notices {
    pub wishes: Wishes,
    pub paused: bool,
    pub quiet_button: bool,
    pub mode: Mode,
    pub panel_seconds: u8,
    pub pulse: bool,
    pub routes: BTreeMap<String, Route>,
}

impl Default for Notices {
    fn default() -> Self {
        Self {
            wishes: Wishes::default(),
            paused: false,
            quiet_button: false,
            mode: Mode::Banner,
            panel_seconds: 8,
            pulse: true,
            routes: BTreeMap::new(),
        }
    }
}

impl Notices {
    pub fn cleaned(mut self) -> Self {
        let mut seen = BTreeSet::new();
        self.wishes.order.retain(|id| !id.trim().is_empty() && seen.insert(id.clone()));
        let off = &self.wishes.sources_off;
        self.wishes.sources_on.retain(|key| !off.contains(key));
        self.panel_seconds = self.panel_seconds.clamp(3, 10);
        self
    }

    pub fn route(&self, plugin: &str, id: &str) -> Route {
        self.routes.get(&format!("{plugin}#{id}")).copied().unwrap_or_default()
    }

    pub fn set_source(&mut self, plugin: &str, id: &str, enabled: Option<bool>) {
        let key = (plugin.to_owned(), id.to_owned());
        self.wishes.sources_off.remove(&key);
        self.wishes.sources_on.remove(&key);
        match enabled {
            Some(true) => { self.wishes.sources_on.insert(key); }
            Some(false) => { self.wishes.sources_off.insert(key); }
            None => {}
        }
    }
}
