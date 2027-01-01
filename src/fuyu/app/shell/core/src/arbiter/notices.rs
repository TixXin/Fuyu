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
    Peek,
    Flip,
    Glance,
    Tag,
    Jelly,
    Ripple,
    Pointer,
    Drop,
    Window,
}

impl Mode {
    pub const ALL: [Self; 12] = [
        Self::Peek, Self::Banner, Self::Panel, Self::Flip, Self::Line, Self::Drop,
        Self::Jelly, Self::Ripple, Self::Tag, Self::Window, Self::Pointer, Self::Glance,
    ];

    pub fn suits_everything(self) -> bool {
        !matches!(self, Self::Tag | Self::Window | Self::Pointer)
    }

    pub fn split(self) -> (Self, Option<Self>) {
        match self {
            Self::Line | Self::Banner | Self::Panel => (self, None),
            Self::Peek | Self::Tag | Self::Jelly | Self::Pointer | Self::Drop | Self::Window => (Self::Banner, Some(self)),
            Self::Flip | Self::Glance | Self::Ripple => (Self::Line, Some(self)),
        }
    }

    pub fn joined(self, form: Option<Self>) -> Self {
        form.filter(|form| form.split() == (self, Some(*form))).unwrap_or(self)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Route {
    pub mode: Option<Mode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<Mode>,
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
    #[serde(skip_serializing_if = "Option::is_none")]
    pub form: Option<Mode>,
    pub panel_seconds: u8,
    pub pulse: bool,
    pub waits: bool,
    pub missed: bool,
    pub merges: bool,
    pub brief: bool,
    pub tide: bool,
    pub edge: bool,
    pub routes: BTreeMap<String, Route>,
}

impl Default for Notices {
    fn default() -> Self {
        Self {
            wishes: Wishes::default(),
            paused: false,
            quiet_button: false,
            mode: Mode::Banner,
            form: None,
            panel_seconds: 8,
            pulse: true,
            waits: false,
            missed: false,
            merges: false,
            brief: false,
            tide: false,
            edge: false,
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
        self.mode = self.mode.joined(self.form.take());
        for route in self.routes.values_mut() {
            let form = route.form.take();
            route.mode = route.mode.map(|mode| mode.joined(form));
        }
        self
    }

    pub fn stored(mut self) -> Self {
        (self.mode, self.form) = self.mode.joined(self.form).split();
        for route in self.routes.values_mut() {
            if let Some(mode) = route.mode {
                let (mode, form) = mode.joined(route.form).split();
                (route.mode, route.form) = (Some(mode), form);
            }
        }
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
