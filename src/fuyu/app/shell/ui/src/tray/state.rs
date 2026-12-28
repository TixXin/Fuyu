use app_kit::icon::IconSource;
use app_shell_core::tray::{
    CardOffer, Command, Contents, Deed, IslandNow, PageBinding, TraySettings, TrayStyle, icon_shown,
    shown_cards,
};
use gpui::SharedString;

use crate::Standing;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Choice {
    pub id: SharedString,
    pub name: SharedString,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Feature {
    pub plugin: SharedString,
    pub id: SharedString,
    pub name: SharedString,
    pub icon: IconSource,
    pub shortcut: SharedString,
    pub on: bool,
    pub settings: SharedString,
    pub choices: Vec<Choice>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Page {
    pub key: SharedString,
    pub binding: Option<PageBinding>,
    pub name: SharedString,
    pub icon: IconSource,
}

impl Page {
    pub fn deed(&self) -> Deed {
        let key = self.key.to_string();
        match &self.binding {
            Some(binding) => Deed::BoundPage { key, binding: binding.clone() },
            None => Deed::Page { key },
        }
    }
}

impl super::TrayCard {
    pub fn offers_page(&self, key: &str, binding: &PageBinding, island_on: bool) -> bool {
        self.settings.style == TrayStyle::Entry
            && icon_shown(self.settings.visible, island_on)
            && self.state.pages.iter().any(|page| {
                page.key == key && page.binding.as_ref() == Some(binding)
            })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub plugin: SharedString,
    pub id: SharedString,
    pub name: SharedString,
    pub icon: IconSource,
    pub on: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub plugin: SharedString,
    pub from: SharedString,
    pub title: SharedString,
    pub standing: Standing,
    pub empty: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayState {
    pub version: SharedString,
    pub update: Option<SharedString>,
    pub island: IslandNow,
    pub features: Vec<Feature>,
    pub pages: Vec<Page>,
    pub switches: Vec<Switch>,
    pub quiet: Option<bool>,
    pub starts_with_system: Option<bool>,
    pub cards: Vec<Card>,
    pub commands: Vec<Command>,
}

impl TrayState {
    pub(super) fn shown_cards(&self, settings: &TraySettings) -> Vec<Card> {
        let offer = |card: &Card| CardOffer {
            plugin: card.plugin.to_string(),
            empty: card.empty,
        };
        let offers: Vec<CardOffer> = self.cards.iter().map(offer).collect();
        let named = |plugin: &str| self.cards.iter().find(|card| card.plugin == plugin);
        let shown = shown_cards(&settings.cards, &offers).into_iter();
        shown.filter_map(named).cloned().collect()
    }

    pub(super) fn contents(&self, cards: usize) -> Contents {
        let own = [self.quiet, self.starts_with_system];
        Contents {
            pages: self.pages.len(),
            switches: self.switches.len() + own.into_iter().flatten().count(),
            cards,
            commands: self.commands.len(),
        }
    }

    pub(super) fn shown_features(&self, style: TrayStyle) -> &[Feature] {
        &self.features[..self.features.len().min(style.features())]
    }

    pub(super) fn expect(&mut self, deed: &Deed) {
        match deed {
            Deed::Island(step) => self.island = step.leads_to(),
            Deed::Quiet(on) => self.quiet = Some(*on),
            Deed::StartWithSystem(on) => self.starts_with_system = Some(*on),
            Deed::Switch { plugin, id, on } => {
                let mut switches = self.switches.iter_mut();
                let same = |one: &&mut Switch| one.plugin == *plugin && one.id == *id;
                if let Some(switch) = switches.find(same) {
                    switch.on = *on;
                }
            }
            _ => {}
        }
    }
}
