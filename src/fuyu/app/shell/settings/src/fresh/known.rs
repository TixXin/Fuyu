use std::collections::BTreeMap;

use app_kernel::Preferences;
use app_kit::Lang;
use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language},
    tray::TraySettings,
    wing::WingSettings,
};

use crate::{
    Facts, FreshFacts, MacSettings, Offer, PluginPatchError, Source,
    pages::Now,
    proxy::{Draft, Proxy},
};

#[derive(Default)]
pub(super) struct Known {
    pub(super) facts: Facts,
    pub(super) plugins: BTreeMap<String, Result<super::plugin_edit::Owner, PluginPatchError>>,
    pub(super) notices: super::notices::Snapshot,
    pub(super) island: IslandSettings,
    pub(super) look: super::appearance::Snapshot,
    pub(super) language: Language,
    pub(super) language_error: Option<String>,
    pub(super) island_off: bool,
    pub(super) visibility_error: Option<String>,
    pub(super) desktop: Saved,
    pub(super) tray: TraySettings,
    pub(super) tray_cards: Vec<Offer>,
    pub(super) wings: WingSettings,
    pub(super) mac: MacSettings,
    pub(super) proxy: Proxy,
    pub(super) draft: Draft,
}

impl Known {
    pub(super) fn read(source: &dyn Source) -> Self {
        let proxy = source.proxy().0;
        let (language, language_error) = source.language();
        let FreshFacts { facts, snapshots } = source.fresh_facts();
        let plugins = snapshots.into_iter().map(|(id, snapshot)| {
            let owner = snapshot.and_then(|saved| super::plugin_edit::Owner::open(&facts, &id, saved));
            (id, owner)
        }).collect();
        Self {
            facts,
            plugins,
            notices: super::notices::Snapshot::read(source),
            island: source.island().0,
            look: source.read_look().into(),
            language,
            language_error,
            island_off: source.island_off(),
            visibility_error: None,
            desktop: source.desktop().0,
            tray: source.tray().0,
            tray_cards: source.tray_cards(),
            wings: source.wings().0,
            mac: source.mac().0,
            draft: Draft::of(&proxy),
            proxy,
        }
    }

    pub(super) fn checked(mut self, kept: &Preferences) -> Self {
        self.visibility_error = kept.get::<bool>("island_off").err();
        self
    }

    pub(super) fn is_proxy_saved(&self) -> bool {
        self.draft == Draft::of(&self.proxy)
    }

    pub(super) const fn now(&self, lang: Lang) -> Now<'_> {
        Now {
            island: &self.island,
            look: &self.look.shown,
            language: self.language,
            desktop: &self.desktop,
            tray: &self.tray,
            tray_cards: self.tray_cards.as_slice(),
            wings: &self.wings,
            mac: &self.mac,
            is_mac: cfg!(target_os = "macos"),
            proxy: &self.proxy,
            draft: &self.draft,
            facts: &self.facts,
            lang,
        }
    }
}
