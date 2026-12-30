use std::collections::{HashMap, HashSet};

use app_kernel::{Status, SwitchSnapshot, supports_runtime};
use app_kit::{Lang, switch_table::Switch};
use app_shell_core::bar::items::Placement;
use fuyu_api::PluginRuntime;
use gpui::SharedString;
use serde::Deserialize;

use crate::{Card, Facts, IslandSnapshot, Offer, PluginSwitches, Source, Word, fresh::known::Known, island, spec::said};

pub(super) fn original(snapshot: &IslandSnapshot) -> Result<&[Placement], Word> {
    let unread = Word::PlaceBarUnknown;
    let raw = snapshot.raw.as_ref().ok().and_then(|raw| raw.as_object())
        .filter(|_| snapshot.trouble.is_none()).ok_or(unread)?;
    let items = &snapshot.shown.bar_items;
    let Some(saved) = raw.get("bar_items") else {
        return items.is_empty().then_some(items.as_slice()).ok_or(unread);
    };
    let saved = saved.as_array().filter(|list| list.len() == items.len()).ok_or(unread)?;
    let mut keys = HashSet::with_capacity(items.len());
    for (raw, item) in saved.iter().zip(items) {
        if item.id.trim().is_empty() || !raw.get("zone").is_some_and(serde_json::Value::is_string)
            || Placement::deserialize(raw).as_ref().ok() != Some(item)
        {
            return Err(unread);
        }
        if !keys.insert(&item.id) {
            return Err(Word::PlaceBarRepeated);
        }
    }
    Ok(items)
}

struct Offers<'a> {
    facts: &'a Facts,
    switches: &'a PluginSwitches,
    entries: HashMap<&'a str, Vec<&'a Offer>>,
    owners: HashMap<&'a str, Option<&'a Card>>,
}

impl<'a> Offers<'a> {
    fn new(facts: &'a Facts, switches: &'a PluginSwitches) -> Self {
        let mut entries = HashMap::<_, Vec<_>>::new();
        for offer in &facts.bar {
            entries.entry(offer.key.as_str()).or_default().push(offer);
        }
        let mut owners = HashMap::new();
        for card in &facts.cards {
            owners.entry(card.plugin.as_str()).and_modify(|one| *one = None).or_insert(Some(card));
        }
        Self { facts, switches, entries, owners }
    }

    fn find(&self, key: &str) -> Result<(&Offer, &Card, Option<&SwitchSnapshot>), Word> {
        let unknown = Word::PlaceBarSource;
        let [offer] = self.entries.get(key).ok_or(unknown)?.as_slice() else {
            return Err(Word::PlaceBarOffer);
        };
        let (id, item) = key.split_once('#').ok_or(unknown)?;
        if id.is_empty() || item.is_empty() || item.contains('#') || id != id.trim() || item != item.trim() || self.facts.owner(key) != id {
            return Err(unknown);
        }
        let card = self.owners.get(id).copied().flatten().ok_or(unknown)?;
        if !supports_runtime(card.runtime)
            || matches!(card.status, Status::Off { .. } | Status::NotNeeded | Status::Updating | Status::Broken { .. })
        {
            return Err(unknown);
        }
        let installation = if self.switches.available() {
            let saved = self.switches.for_card(card).map_err(|_| unknown)?;
            if !saved.saved_on() || saved.paused() || saved.runtime_blocked() {
                return Err(unknown);
            }
            Some(saved)
        } else {
            None
        };
        Ok((offer, card, installation))
    }
}

pub(in crate::fresh::places) struct Items<'a> {
    known: &'a Known,
    saved: Result<&'a [Placement], Word>,
    offers: Offers<'a>,
}

impl<'a> Items<'a> {
    pub(in crate::fresh::places) fn read(known: &'a Known) -> Self {
        let saved = known.gestures.as_deref().ok_or(Word::PlaceBarUnknown).and_then(original).and_then(|items| {
            (items == known.island.bar_items).then_some(items).ok_or(Word::PlaceBarUnknown)
        });
        Self { known, saved, offers: Offers::new(&known.facts, &known.switches) }
    }

    pub(in crate::fresh::places) fn switch(&self, key: &str, mut title: SharedString, lang: Lang) -> Switch {
        if let Some(offers) = self.offers.entries.get(key).filter(|list| list.len() > 1) {
            let mut names: Vec<_> = offers.iter().map(|offer| said(&offer.title, lang)).filter(|name| !name.is_empty()).collect();
            names.sort();
            names.dedup();
            if !names.is_empty() {
                title = names.join(" / ").into();
            }
        }
        let id = SharedString::from(key.to_owned());
        match self.saved.and_then(|_| self.offers.find(key)) {
            Ok(_) => Switch::new(id, title, island::is_on_island(&self.known.island, key)),
            Err(why) => Switch::new(id, title, false).blocked(why.shared(lang)),
        }
    }

    pub(super) fn plan(&self, key: &str, on: bool) -> Result<Option<Change>, Word> {
        let before = self.saved?;
        let (offer, card, installation) = self.offers.find(key)?;
        if island::is_on_island(&self.known.island, key) == on {
            return Ok(None);
        }
        let mut after = before.to_vec();
        match after.iter_mut().find(|item| item.id == key) {
            Some(item) => item.hidden = !on,
            None => after.push(Placement { hidden: !on, ..Placement::new(key, Default::default()) }),
        }
        Ok(Some(Change {
            offer: (*offer).clone(), runtime: card.runtime, version: card.version.clone(), official: card.official,
            installation: installation.cloned(), before: before.to_vec(), after,
        }))
    }

    pub(super) fn can_undo(&self, change: &Change) -> bool {
        self.saved == Ok(change.after.as_slice()) && change.matches(&self.offers)
    }
}

pub(super) struct Change {
    pub offer: Offer,
    runtime: PluginRuntime,
    version: String,
    official: bool,
    installation: Option<SwitchSnapshot>,
    pub before: Vec<Placement>,
    pub after: Vec<Placement>,
}

impl Change {
    pub(super) fn current(&self, source: &dyn Source) -> bool {
        let (fresh, switches) = source.fresh_facts_with_switches();
        self.matches(&Offers::new(&fresh.facts, &switches))
    }

    fn matches(&self, offers: &Offers) -> bool {
        let Ok((offer, card, installation)) = offers.find(&self.offer.key) else { return false };
        *offer == self.offer && card.runtime == self.runtime && card.version == self.version
            && card.official == self.official && match (&self.installation, installation) {
                (None, None) => true,
                (Some(was), Some(now)) => was.same_installation(now),
                _ => false,
            }
    }
}
