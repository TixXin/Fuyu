use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Trigger {
    #[default]
    Hover,
    Click,
    Preview,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CollapseMode {
    #[default]
    Leave,
    Outside,
    Manual,
}

impl Trigger {
    pub fn from_name(name: &str) -> Self {
        match name {
            "click" => Self::Click,
            "preview" => Self::Preview,
            _ => Self::Hover,
        }
    }
}

impl CollapseMode {
    pub fn from_name(name: &str) -> Option<Self> {
        Some(match name {
            "leave" => Self::Leave,
            "outside" => Self::Outside,
            "manual" => Self::Manual,
            _ => return None,
        })
    }

    pub fn after_trigger_change(self, before: Trigger, after: Trigger) -> Self {
        if self == Self::Manual || before == after {
            self
        } else if after == Trigger::Hover {
            Self::Leave
        } else if before == Trigger::Hover {
            Self::Outside
        } else {
            self
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Holds {
    pages: BTreeSet<String>,
}

impl Holds {
    pub fn set(&mut self, page: &str, held: bool) -> bool {
        if held {
            self.pages.insert(page.to_owned())
        } else {
            self.pages.remove(page)
        }
    }

    pub fn holds(&self, page: Option<&str>) -> bool {
        page.is_some_and(|page| self.pages.contains(page))
    }

    pub fn retain(&mut self, keep: impl Fn(&str) -> bool) {
        self.pages.retain(|page| keep(page));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Leaving {
    pub opened_by_hover: bool,
    pub focused: bool,
    pub quiet: bool,
    pub overlay_open: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct CollapseRules<'a> {
    pub mode: CollapseMode,
    pub by_page: &'a BTreeMap<String, CollapseMode>,
    pub page: Option<&'a str>,
    pub held: bool,
}

impl CollapseRules<'_> {
    pub fn mode(&self) -> CollapseMode {
        self.page
            .and_then(|page| self.by_page.get(page).copied())
            .unwrap_or(self.mode)
    }

    pub fn on_leave(&self, leaving: Leaving) -> bool {
        if leaving.overlay_open || leaving.quiet || self.held {
            return false;
        }
        match self.mode() {
            CollapseMode::Leave => true,
            CollapseMode::Outside => leaving.opened_by_hover || !leaving.focused,
            CollapseMode::Manual => false,
        }
    }

    pub fn on_blur(&self) -> bool {
        !self.held && self.mode() != CollapseMode::Manual
    }

    pub fn on_blank_click(&self) -> bool {
        self.mode() != CollapseMode::Manual
    }

    pub fn shows_button(&self) -> bool {
        self.held || self.mode() == CollapseMode::Manual
    }
}
