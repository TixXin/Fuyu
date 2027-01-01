use std::sync::Arc;

use app_kernel::{Status, SwitchError, SwitchSnapshot, supports_runtime};
use app_kit::{Lang, form::Value};
use app_shell_core::{pages::layout::Dock, wing::WingSettings};
use fuyu_api::PluginRuntime;
use gpui::SharedString;
use serde_json::Value as Json;

use crate::{Facts, IslandEdit, IslandError, IslandSnapshot, PluginSwitches, Source, Word, fresh::known::Known, island, wings};
use super::{Failure, HOME_PAGE, PREFIX};

#[derive(Clone)]
struct Owner {
    id: String,
    runtime: PluginRuntime,
    version: String,
    official: bool,
    installation: Option<SwitchSnapshot>,
}

fn owner(facts: &Facts, switches: &PluginSwitches, page: &str) -> Result<Option<Owner>, Failure> {
    let mut offers = facts.pages.iter().filter(|offer| offer.key == page);
    let offer = offers.next().ok_or(Failure::Page)?;
    if offers.next().is_some() || page.is_empty() {
        return Err(Failure::Page);
    }
    if page == HOME_PAGE {
        return Ok(None);
    }
    let id = offer.plugin();
    let mut cards = facts.cards.iter().filter(|card| card.plugin == id);
    let card = cards.next().ok_or(Failure::Page)?;
    if id.is_empty() || page.len() <= id.len() + 1 || cards.next().is_some()
        || !supports_runtime(card.runtime) || matches!(card.status, Status::Off { .. } | Status::NotNeeded | Status::Updating)
    {
        return Err(Failure::Page);
    }
    let installation = match switches.for_card(card) {
        Ok(saved) if saved.saved_on() && !saved.paused() && !saved.runtime_blocked() => Some(saved.clone()),
        Err(SwitchError::Unavailable) => None,
        _ => return Err(Failure::Page),
    };
    Ok(Some(Owner { id: id.to_owned(), runtime: card.runtime, version: card.version.clone(), official: card.official, installation }))
}

pub(in crate::fresh) fn label(facts: &Facts, key: &str, title: &SharedString, lang: Lang) -> SharedString {
    let Some(page) = key.strip_prefix(PREFIX) else { return title.clone() };
    let Some(offer) = facts.pages.iter().find(|offer| offer.key == page) else { return title.clone() };
    let Some(card) = facts.card(offer.plugin()) else { return title.clone() };
    let runtime = Word::runtime(card.runtime).text(lang);
    let apart = facts.told_apart(card, lang);
    if let Some(apart) = apart {
        format!("{title} · {runtime} · {apart}").into()
    } else {
        format!("{title} · {runtime}").into()
    }
}

pub(super) fn input(dock: Dock) -> Value {
    Value::Text(match dock {
        Dock::Left => "left",
        Dock::Right => "right",
        Dock::Top => wings::TOP,
    }.into())
}

pub(super) fn target(value: &Value) -> Option<Dock> {
    let Value::Text(text) = value else { return None };
    match text.as_ref() {
        "left" => Some(Dock::Left),
        "right" => Some(Dock::Right),
        wings::TOP => Some(Dock::Top),
        _ => None,
    }
}

fn raw(snapshot: &IslandSnapshot) -> Result<&Json, Failure> {
    if snapshot.trouble.is_some() {
        return Err(Failure::Unread);
    }
    snapshot.raw.as_ref().ok().filter(|raw| raw.is_object()).ok_or(Failure::Unread)
}

fn position(snapshot: &IslandSnapshot, page: &str) -> Result<Dock, Failure> {
    let mut value = raw(snapshot)?;
    let shown = snapshot.shown.layout.docks.get(page).copied();
    for key in ["layout", "docks", page] {
        let Some(next) = value.as_object().ok_or(Failure::Unread)?.get(key) else {
            return if shown.is_none() { Ok(Dock::Top) } else { Err(Failure::Unread) };
        };
        value = next;
    }
    match (value.as_str(), shown) {
        (Some("left"), Some(Dock::Left)) => Ok(Dock::Left),
        (Some("right"), Some(Dock::Right)) => Ok(Dock::Right),
        (Some("left" | "right"), None) => Err(Failure::Overflow),
        _ => Err(Failure::Unread),
    }
}

fn sides(wings: &WingSettings) -> [bool; 2] {
    [wings.left.on, wings.right.on]
}

#[derive(Clone)]
pub(in crate::fresh) struct Row {
    pub(super) key: SharedString,
    pub(super) title: SharedString,
    pub(super) before: Dock,
    snapshot: Arc<IslandSnapshot>,
    sides: [bool; 2],
    owner: Option<Owner>,
}

impl Row {
    pub(in crate::fresh) fn read(known: &Known, key: SharedString, title: SharedString) -> Result<Self, Failure> {
        let page = key.strip_prefix(PREFIX).ok_or(Failure::Page)?;
        let snapshot = known.gestures.clone().ok_or(Failure::Unread)?;
        let before = position(&snapshot, page)?;
        if known.wings_unread || known.island.layout.docks.get(page).copied().unwrap_or_default() != before {
            return Err(Failure::Unread);
        }
        let owner = owner(&known.facts, &known.switches, page)?;
        Ok(Self { key, title, before, snapshot, sides: sides(&known.wings), owner })
    }

    pub(in crate::fresh) fn before_dock(&self) -> Dock {
        self.before
    }

    pub(in crate::fresh) fn page(&self) -> &str {
        &self.key[PREFIX.len()..]
    }

    pub(in crate::fresh) fn installation(&self) -> Result<Option<SwitchSnapshot>, Failure> {
        self.owner.as_ref().map(|owner| {
            owner.installation.clone().filter(|original| !original.hunted()).ok_or(Failure::Page)
        }).transpose()
    }

    pub(in crate::fresh) fn check_source(&self, facts: &Facts, switches: &PluginSwitches) -> Result<(), Failure> {
        self.check_owner(facts, switches)?;
        if let Some(original) = self.installation()?
            && (facts.owner(self.page()) != original.id()
                || !switches.current_for(&original).is_ok_and(|now| !now.hunted()))
        {
            return Err(Failure::Page);
        }
        Ok(())
    }

    fn check_owner(&self, facts: &Facts, switches: &PluginSwitches) -> Result<(), Failure> {
        match (&self.owner, owner(facts, switches, self.page())?) {
            (None, None) => Ok(()),
            (Some(was), Some(now)) if was.id == now.id && was.runtime == now.runtime
                && was.version == now.version && was.official == now.official => match (&was.installation, &now.installation) {
                (None, None) => Ok(()),
                (Some(a), Some(b)) if a.same_installation(b) => Ok(()),
                _ => Err(Failure::Page),
            },
            _ => Err(Failure::Page),
        }
    }

    fn check_sides(&self, now: &WingSettings, to: Dock) -> Result<(), Failure> {
        let [left, right] = sides(now);
        match (left != self.sides[0], right != self.sides[1]) {
            (true, true) => Err(Failure::Both),
            (true, _) => Err(Failure::Side(Dock::Left)),
            (_, true) => Err(Failure::Side(Dock::Right)),
            _ if !left && !right => Err(Failure::Both),
            _ if to == Dock::Left && !left || to == Dock::Right && !right => Err(Failure::Side(to)),
            _ => Ok(()),
        }
    }

    pub(in crate::fresh) fn check_position(&self, snapshot: &IslandSnapshot, expected: Dock) -> Result<(), Failure> {
        let now = position(snapshot, self.page())?;
        if now == expected { Ok(()) } else { Err(Failure::Moved(now)) }
    }

    pub(in crate::fresh) fn plan(&self, known: &Known, to: Dock) -> Result<IslandEdit, Failure> {
        self.checked_plan(known, to, false)
    }

    pub(in crate::fresh) fn seat_sides(&self, now: &WingSettings, to: Dock, visibility_only: bool) -> Result<(), Failure> {
        if visibility_only && to == self.before && sides(now) == self.sides {
            return Ok(());
        }
        self.check_sides(now, to)
    }

    pub(in crate::fresh) fn checked_plan(&self, known: &Known, to: Dock, visibility_only: bool) -> Result<IslandEdit, Failure> {
        self.check_owner(&known.facts, &known.switches)?;
        if known.wings_unread {
            return Err(Failure::Unread);
        }
        self.seat_sides(&known.wings, to, visibility_only)?;
        self.check_position(known.gestures.as_deref().ok_or(Failure::Unread)?, self.before)?;
        let shown = &self.snapshot.shown;
        let mut proposed = shown.clone();
        let value = input(to);
        if !island::store(&mut proposed, &known.facts, &self.key, &value) {
            return Err(Failure::Unread);
        }
        if proposed.layout.clone().cleaned().docks != proposed.layout.docks {
            return Err(Failure::Full);
        }
        IslandEdit::plan(raw(&self.snapshot)?, shown, &mut proposed, &known.facts, &self.key, &value, self.sides)
            .map_err(|_| Failure::Unread)
    }

    pub(in crate::fresh) fn saved(mut self, snapshot: Arc<IslandSnapshot>, to: Dock) -> Self {
        self.before = to;
        self.snapshot = snapshot;
        self
    }

    pub(in crate::fresh) fn write(&self, source: &dyn Source, edit: &IslandEdit, to: Dock) -> Result<IslandSnapshot, Failure> {
        let (fresh, switches) = source.fresh_facts_with_switches();
        self.check_owner(&fresh.facts, &switches)?;
        let result = source.edit_island(edit);
        let snapshot = source.island_snapshot();
        let (wings, trouble) = source.wings();
        if trouble.is_some() {
            return Err(Failure::Unread);
        }
        self.check_sides(&wings, to)?;
        match result {
            Ok(_) => {
                let current = position(&snapshot, self.page())?;
                if current == self.before {
                    return Err(Failure::Write);
                }
                if current != to {
                    return Err(Failure::Moved(current));
                }
                if !edit.current(raw(&snapshot)?) {
                    return Err(Failure::Unread);
                }
                Ok(snapshot)
            }
            Err(IslandError::Conflict) => {
                self.check_position(&snapshot, self.before)?;
                let mut layout = snapshot.shown.layout.clone();
                layout.set_dock(self.page(), to);
                if layout.clone().cleaned().docks != layout.docks { Err(Failure::Full) } else { Err(Failure::Changed) }
            }
            Err(IslandError::Invalid | IslandError::Unavailable) => Err(Failure::Unread),
            Err(_) => Err(Failure::Write),
        }
    }
}
