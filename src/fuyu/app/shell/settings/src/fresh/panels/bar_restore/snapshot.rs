use std::{collections::{HashMap, HashSet}, sync::{Arc, Weak}};

use app_kernel::{Status, SwitchSnapshot, is_plugin_id, is_version, supports_runtime};
use app_shell_core::bar::items::Placement;
use fuyu_api::PluginRuntime;
use serde::Deserialize;
use serde_json::Value;

use super::{FreshSettings, ID, Word};
use crate::{BarItemsSave, BarMoveReceipt, BarMoveSave, Facts, IslandSnapshot, Offer, PluginSwitches, Source};

struct Origin {
    offer: Offer,
    runtime: PluginRuntime,
    version: String,
    official: bool,
    installation: Option<SwitchSnapshot>,
}

impl Origin {
    fn same(&self, now: &Self) -> bool {
        self.offer == now.offer && self.runtime == now.runtime && self.version == now.version
            && self.official == now.official && match (&self.installation, &now.installation) {
                (Some(before), Some(after)) => before.same_installation(after),
                (None, None) => true,
                _ => false,
            }
    }
}

fn origins(items: &[Placement], facts: &Facts, switches: &PluginSwitches) -> Result<Vec<Origin>, Word> {
    let mut offers = HashMap::new();
    let mut cards = HashMap::new();
    for offer in &facts.bar {
        if offers.insert(offer.key.as_str(), offer).is_some() {
            return Err(Word::BarRepeatOffer);
        }
    }
    for card in &facts.cards {
        cards.entry(card.plugin.as_str()).and_modify(|entry| *entry = None).or_insert(Some(card));
    }
    let unknown = Word::PlaceBarSource;
    items.iter().map(|item| {
        let key = item.id.as_str();
        let (plugin, point) = key.split_once('#').ok_or(unknown)?;
        if !is_plugin_id(plugin) || point.is_empty() || point.contains(['#', '|'])
            || point.contains(char::is_whitespace) || point.contains(char::is_control)
        {
            return Err(unknown);
        }
        let offer = *offers.get(key).ok_or(Word::BarIncomplete)?;
        let card = cards.get(plugin).copied().flatten().ok_or(unknown)?;
        if facts.owner(key) != plugin || !is_version(&card.version) || !supports_runtime(card.runtime)
            || matches!(card.status, Status::NotNeeded | Status::Updating | Status::Off { .. } | Status::Broken { .. })
        {
            return Err(unknown);
        }
        let installation = if switches.available() {
            let saved = switches.for_card(card).map_err(|_| unknown)?;
            if !saved.saved_on() || saved.paused() || saved.runtime_blocked() {
                return Err(unknown);
            }
            Some(saved.clone())
        } else {
            None
        };
        Ok(Origin {
            offer: offer.clone(), runtime: card.runtime, version: card.version.clone(),
            official: card.official, installation,
        })
    }).collect()
}

fn raw(snapshot: &IslandSnapshot) -> Result<&[Value], Word> {
    let unread = Word::PlaceBarUnknown;
    let island = snapshot.raw.as_ref().ok().and_then(Value::as_object)
        .filter(|_| snapshot.trouble.is_none()).ok_or(unread)?;
    let items = island.get("bar_items").and_then(Value::as_array)
        .filter(|items| items.len() == snapshot.shown.bar_items.len()).ok_or(unread)?;
    let mut ids = HashSet::new();
    for (item, shown) in items.iter().zip(&snapshot.shown.bar_items) {
        if !ids.insert(&shown.id) {
            return Err(Word::BarRepeatSaved);
        }
        if !item.get("zone").is_some_and(Value::is_string) || Placement::deserialize(item).as_ref().ok() != Some(shown) {
            return Err(unread);
        }
        if item.as_object().ok_or(unread)?.keys().any(|k| !matches!(k.as_str(), "id" | "zone" | "hidden" | "in_more")) {
            return Err(Word::BarExtraData);
        }
    }
    Ok(items)
}

pub(super) struct Plan {
    source: Weak<dyn Source>,
    original: Vec<Placement>,
    raw: Vec<Value>,
    origins: Vec<Origin>,
}

impl Plan {
    pub(super) fn capture(view: &FreshSettings) -> Result<Arc<Self>, Word> {
        let known = &view.known;
        let snapshot = known.gestures.as_deref().ok_or(Word::PlaceBarUnknown)?;
        let raw = raw(snapshot)?;
        let saved = &snapshot.shown.bar_items;
        let origins = origins(saved, &known.facts, &known.switches)?;
        if saved != &known.island.bar_items || view.panels.index.bar_scope(ID) != Some(saved.as_slice()) {
            return Err(Word::PlaceBarChanged);
        }
        Ok(Arc::new(Self {
            source: Arc::downgrade(&view.source), original: saved.clone(), raw: raw.to_vec(), origins,
        }))
    }

    pub(super) fn count(&self) -> usize {
        self.original.len()
    }

    pub(super) fn items(&self, lang: app_kit::Lang) -> String {
        self.origins.iter().map(|item| {
            format!("{} · {}", item.offer.key, Word::runtime(item.runtime).text(lang))
        }).collect::<Vec<_>>().join("\n")
    }

    fn same(&self, facts: &Facts, switches: &PluginSwitches) -> bool {
        origins(&self.original, facts, switches).is_ok_and(|now| {
            self.origins.iter().zip(&now).all(|(before, after)| before.same(after))
        })
    }

    fn expected(&self, snapshot: &IslandSnapshot, undo: bool) -> bool {
        raw(snapshot).is_ok_and(|items| if undo { items.is_empty() } else { items == self.raw })
    }

    pub(super) fn current(&self, view: &FreshSettings, undo: bool) -> bool {
        let known = &view.known;
        Weak::ptr_eq(&self.source, &Arc::downgrade(&view.source))
            && known.gestures.as_ref().is_some_and(|s| {
                s.shown.bar_items == known.island.bar_items && self.expected(s, undo)
            })
            && (undo || view.panels.index.bar_scope(ID) == Some(&self.original))
            && self.same(&known.facts, &known.switches)
    }

    pub(super) fn verified(&self, source: &dyn Source) -> bool {
        let (fresh, switches) = source.fresh_facts_with_switches();
        self.same(&fresh.facts, &switches)
    }

    fn read(&self, source: &dyn Source) -> Option<IslandSnapshot> {
        let snapshot = source.island_snapshot();
        let (now, trouble) = source.island();
        (trouble.is_none() && now.bar_items == snapshot.shown.bar_items).then_some(snapshot)
    }

    pub(super) fn run(&self, receipt: Option<BarMoveReceipt>, source: &dyn Source, active: Weak<()>) -> Result<Written, Word> {
        let undo = receipt.is_some();
        if !std::ptr::addr_eq(self.source.as_ptr(), source) || active.upgrade().is_none() {
            return Err(Word::PlaceBarChanged);
        }
        let changed = if undo { Word::BarResetExpired } else { Word::PlaceBarChanged };
        let before = self.read(source).ok_or(changed)?;
        if !self.expected(&before, undo) {
            return Err(changed);
        }
        if active.upgrade().is_none() {
            return Err(Word::PlaceBarChanged);
        }
        let saved = if let Some(mut receipt) = receipt {
            match receipt.undo().map_err(|_| Word::BarResetMiss)? {
                BarItemsSave::Saved => None,
                BarItemsSave::Unchanged => return Err(Word::BarNoChange),
                BarItemsSave::Conflict => return Err(Word::BarResetExpired),
            }
        } else {
            let ids: Vec<_> = self.original.iter().map(|item| item.id.clone()).collect();
            match source.clear_bar_items(&self.original, &ids).map_err(|_| Word::BarResetMiss)? {
                BarMoveSave::Saved(receipt) => Some(receipt),
                BarMoveSave::Unchanged => return Err(Word::BarNoChange),
                BarMoveSave::Conflict => return Err(Word::PlaceBarChanged),
            }
        };
        let snapshot = self.read(source).ok_or(Word::PlaceBarCheck)?;
        let expected = if undo { self.original.as_slice() } else { &[] };
        if raw(&snapshot).is_err() || snapshot.shown.bar_items != expected || !self.verified(source) {
            return Err(Word::PlaceBarCheck);
        }
        Ok(Written { saved, snapshot })
    }
}

pub(super) struct Written {
    pub saved: Option<BarMoveReceipt>,
    pub snapshot: IslandSnapshot,
}
