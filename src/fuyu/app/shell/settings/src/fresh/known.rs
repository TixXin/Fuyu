use std::{collections::BTreeMap, sync::Arc};

use app_kernel::{Preferences, Status, SwitchError, SwitchSnapshot};
use app_kit::Lang;
use app_shell_core::{
    desktop::settings::Saved,
    settings::{IslandSettings, Language},
    tray::TraySettings,
    wing::WingSettings,
};

use crate::{
    Facts, FreshFacts, MacSettings, Offer, PluginPatchError, Source, desktop,
    pages::Now, permissions,
    proxy::{Draft, Proxy},
};

#[derive(Default)]
pub(super) struct Known {
    pub(super) stamp: u64,
    pub(super) facts: Arc<Facts>,
    pub(super) offered_shop: Option<crate::OfferedShop>,
    pub(super) switches: crate::PluginSwitches,
    pub(super) keys: crate::CommandKeys,
    pub(super) plugins: BTreeMap<String, Result<super::plugin_edit::Owner, PluginPatchError>>,
    pub(super) notices: super::notices::Snapshot,
    pub(super) island: IslandSettings,
    pub(super) gestures: Option<Arc<crate::IslandSnapshot>>,
    pub(super) look: super::appearance::Snapshot,
    pub(super) theme: super::themes::View,
    pub(super) language: Language,
    pub(super) language_error: Option<String>,
    pub(super) island_off: bool,
    pub(super) visibility_error: Option<String>,
    pub(super) desktop: Saved,
    pub(super) providers: super::kept::Providers,
    pub(super) tray: TraySettings,
    pub(super) tray_cards: Vec<Offer>,
    pub(super) wings: WingSettings,
    pub(super) wings_unread: bool,
    pub(super) mac: MacSettings,
    pub(super) proxy: Proxy,
    pub(super) draft: Draft,
}

fn without_idle_widgets(facts: &mut Facts, desk: &Saved) {
    let idle = |offer: &Offer| facts.card(&facts.owner(&offer.key)).is_some_and(|card| matches!(card.status, Status::NotNeeded));
    let kept: Vec<_> = facts.widgets.iter().filter(|offer| desktop::is_on(desk, &offer.key) || !idle(offer)).cloned().collect();
    facts.widgets = kept;
}

impl Known {
    pub(super) fn market_row(&self, good: &crate::Good) -> Result<crate::ShopRow<'_>, crate::PutError> {
        let shop = self.facts.shop.as_ref().ok_or(crate::PutError::Missing)?;
        let at = shop.goods.iter().position(|item| std::ptr::eq(item, good)).ok_or(crate::PutError::Stale)?;
        let offered = self.offered_shop.as_ref().ok_or(crate::PutError::Unavailable)?;
        let row = offered.rows().nth(at).ok_or(crate::PutError::Missing)?;
        if row.good != good {
            return Err(crate::PutError::Stale);
        }
        Ok(row)
    }

    pub(super) fn switch_for(&self, card: &crate::Card) -> Result<&SwitchSnapshot, SwitchError> {
        if !self.facts.card(&card.plugin).is_some_and(|own| std::ptr::eq(own, card)) {
            return Err(SwitchError::Conflict);
        }
        self.switches.for_card(card)
    }

    pub(super) fn saved_on(&self, card: &crate::Card) -> Option<bool> {
        match self.switch_for(card) {
            Ok(snapshot) => Some(snapshot.saved_on()),
            Err(SwitchError::Busy) => self.switches.saved_on(card),
            Err(_) => None,
        }
    }

    pub(super) fn opening() -> Self {
        let permissions = if cfg!(target_os = "macos") { permissions::unasked() } else { Vec::new() };
        Self { facts: Arc::new(Facts { permissions, ..Facts::default() }), ..Self::default() }
    }

    pub(super) fn read(source: &dyn Source) -> Self {
        let proxy = source.proxy().0;
        let (language, language_error) = source.language();
        let states = source.plugin_states();
        let (FreshFacts { mut facts, snapshots }, switches, keys) = source.fresh_facts_with_commands();
        let offered_shop = source.shop_with_offers();
        if let Some(offered) = &offered_shop {
            facts.shop = Some(offered.shop().clone());
        }
        let desktop = source.desktop().0;
        let island = source.island_snapshot();
        let look = super::appearance::Snapshot::from(source.read_look());
        let theme = super::themes::View::read(source, &look.shown);
        let (wings, wings_error) = source.wings();
        let providers = super::kept::providers(states, source.plugin_states(), &facts, &desktop);
        without_idle_widgets(&mut facts, &desktop);
        let plugins = snapshots.into_iter().map(|(id, snapshot)| {
            let owner = snapshot.and_then(|saved| super::plugin_edit::Owner::open(&facts, &id, saved));
            (id, owner)
        }).collect();
        facts.list_up();
        Self {
            stamp: 0,
            facts: Arc::new(facts),
            offered_shop,
            switches,
            keys,
            plugins,
            notices: super::notices::Snapshot::read(source),
            island: island.shown.clone(),
            gestures: Some(Arc::new(island)),
            look,
            theme,
            language,
            language_error,
            island_off: source.island_off(),
            visibility_error: None,
            desktop,
            providers,
            tray: source.tray().0,
            tray_cards: source.tray_cards(),
            wings,
            wings_unread: wings_error.is_some(),
            mac: source.mac().0,
            draft: Draft::of(&proxy),
            proxy,
        }
    }

    pub(super) fn to_look_in(&self) -> Self {
        Self {
            facts: Arc::clone(&self.facts),
            notices: self.notices.clone(),
            island: self.island.clone(),
            gestures: self.gestures.clone(),
            look: self.look.clone(),
            language: self.language,
            language_error: self.language_error.clone(),
            island_off: self.island_off,
            visibility_error: self.visibility_error.clone(),
            desktop: self.desktop.clone(),
            tray: self.tray.clone(),
            tray_cards: self.tray_cards.clone(),
            wings: self.wings.clone(),
            mac: self.mac,
            proxy: self.proxy.clone(),
            draft: self.draft.clone(),
            ..Self::default()
        }
    }

    pub(super) fn checked(mut self, kept: &Preferences) -> Self {
        self.visibility_error = kept.get::<bool>("island_off").err();
        self
    }

    pub(super) fn is_proxy_saved(&self) -> bool {
        self.draft == Draft::of(&self.proxy)
    }

    pub(super) fn now(&self, lang: Lang) -> Now<'_> {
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

#[cfg(test)]
mod tests {
    use app_kit::form::Value;

    use super::*;
    use crate::tests::source::{card, offer};

    #[test]
    fn a_plugin_without_its_partner_app_offers_only_the_widgets_already_out() {
        let mut facts = Facts {
            cards: vec![card("demo/timer", Status::NotNeeded), card("demo/clock", Status::Running)],
            widgets: vec![offer("demo/timer#small"), offer("demo/timer#large"), offer("demo/clock#small")],
            ..Facts::default()
        };
        let mut desk = Saved::default();
        assert!(desktop::store(&mut desk, &desktop::card_key("demo/timer#large"), &Value::Flag(true)));
        without_idle_widgets(&mut facts, &desk);
        let left: Vec<_> = facts.widgets.iter().map(|offer| offer.key.as_str()).collect();
        assert_eq!(left, ["demo/timer#large", "demo/clock#small"]);
    }
}
