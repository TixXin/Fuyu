mod card;
mod group;
mod moves;

use std::collections::BTreeSet;

use app_kernel::{Kernel, PluginState, Preferences};
use app_shell_core::desktop::{MOST, cards::Card, edit::merge, frame::Frame, settings::Saved};
use futures::FutureExt;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::DESKTOP;
use crate::Desk;
pub(super) use card::save_card;
pub(super) use card::save_card_checked;

#[must_use]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DesktopSave {
    Saved,
    Unchanged,
    Conflict,
}

fn items(raw: &Value) -> Result<&[Value], String> {
    match raw.get("items") {
        None => Ok(&[]),
        Some(Value::Array(items)) => Ok(items),
        Some(_) => Err("invalid desktop card list".to_owned()),
    }
}

fn read(raw: Option<&Value>) -> Result<Saved, String> {
    read_layout(raw, false)
}

fn read_layout(raw: Option<&Value>, allow_ambiguous_ids: bool) -> Result<Saved, String> {
    let Some(raw) = raw else { return Ok(Saved::default()) };
    if !raw.is_object() {
        return Err("invalid desktop settings".to_owned());
    }
    let saved = Saved::deserialize(raw).map_err(|_| "invalid desktop settings".to_owned())?;
    let raw = items(raw)?;
    if saved.cards.items.len() != raw.len() || saved.cards.made > u64::MAX / 2 {
        return Err("invalid desktop card list".to_owned());
    }
    let mut ids = BTreeSet::new();
    for (value, card) in raw.iter().zip(&saved.cards.items) {
        if !value.is_object()
            || value.get("click_through").is_some_and(|v| !v.is_boolean())
            || value.get("home").is_some_and(|v| !v.is_object())
            || value.get("settings").is_some_and(|v| !v.is_object())
            || (!allow_ambiguous_ids && value.get("id").is_some()
                && (card.id.trim().is_empty() || !ids.insert(&card.id)))
            || (card.frame != Frame::default() && !card.frame.is_good())
        {
            return Err("invalid desktop card".to_owned());
        }
    }
    let saved = saved.cleaned();
    if saved.cards.items.len() != raw.len() {
        return Err("invalid desktop card list".to_owned());
    }
    Ok(saved)
}

fn patch(raw: &mut Value, before: &Value, after: &Value) {
    if before == after {
        return;
    }
    let (Some(fields), Some(old), Some(new)) = (raw.as_object_mut(), before.as_object(), after.as_object()) else {
        raw.clone_from(after);
        return;
    };
    for key in old.keys().filter(|key| !new.contains_key(*key)) {
        fields.remove(key);
    }
    for (key, value) in new {
        match (old.get(key), fields.get_mut(key)) {
            (Some(was), _) if was == value => {}
            (Some(was), Some(field)) => patch(field, was, value),
            _ => {
                fields.insert(key.clone(), value.clone());
            }
        }
    }
}

fn encoded(card: &Card) -> Result<Value, String> {
    if !serde_json::to_vec(&card.settings).is_ok_and(|bytes| bytes.len() <= 65536) {
        return Err("desktop card settings too large".to_owned());
    }
    serde_json::to_value(card).map_err(|error| error.to_string())
}

fn write(parts: &mut Map<String, Value>, current: &Saved, next: &Saved) -> Result<(), String> {
    write_layout(parts, current, next, false)
}

fn write_layout(
    parts: &mut Map<String, Value>,
    current: &Saved,
    next: &Saved,
    allow_ambiguous_ids: bool,
) -> Result<(), String> {
    let raw = parts.entry(DESKTOP).or_insert_with(|| json!({}));
    if current.settings.on != next.settings.on {
        raw["on"] = Value::Bool(next.settings.on);
    }
    if current.settings.locked != next.settings.locked {
        raw["locked"] = Value::Bool(next.settings.locked);
    }
    if current.cards != next.cards {
        let old = items(raw)?;
        let structure_changed = current.cards.made != next.cards.made
            || current.cards.items.iter().map(|c| &c.id).ne(next.cards.items.iter().map(|c| &c.id));
        let mut list = Vec::with_capacity(next.cards.items.len());
        for card in &next.cards.items {
            let Some(i) = current.cards.items.iter().position(|c| c.id == card.id) else {
                list.push(encoded(card)?);
                continue;
            };
            let before = &current.cards.items[i];
            let mut value = old[i].clone();
            if before != card {
                patch(&mut value, &encoded(before)?, &encoded(card)?);
            }
            if structure_changed && value.get("id").is_none() {
                value["id"] = Value::String(card.id.clone());
            }
            list.push(value);
        }
        raw["items"] = Value::Array(list);
        if structure_changed && raw.get("made").and_then(Value::as_u64).unwrap_or_default() != next.cards.made {
            raw["made"] = Value::from(next.cards.made);
        }
    }
    if &read_layout(Some(raw), allow_ambiguous_ids)? != next {
        return Err("desktop changes cannot be stored without loss".to_owned());
    }
    Ok(())
}

pub(super) fn save(
    kept: &Preferences,
    original: &Saved,
    proposed: &Saved,
) -> Result<DesktopSave, String> {
    commit(kept, original, proposed, None)
}

fn numbered(raw: Option<&Value>, id: &str) -> bool {
    raw.and_then(|value| value.get("items")).and_then(Value::as_array)
        .is_some_and(|list| list.iter().any(|v| v["id"] == id))
}

fn same_instance(before: &Card, now: &Card) -> bool {
    now.plugin == before.plugin
        && now.widget == before.widget
        && (now.revision > before.revision
            || (now.revision == before.revision && now.settings == before.settings))
}

#[derive(Clone, Copy)]
enum WidgetEdit<'a> {
    Add(&'a Card),
    Remove(&'a Card),
    Switch(&'a Card),
    Take(&'a Card),
    Back(&'a [Card]),
}

impl<'a> WidgetEdit<'a> {
    fn undoing(original: &'a Saved, proposed: &'a Saved) -> Option<Self> {
        if proposed.settings != original.settings {
            return None;
        }
        let kept = original.cards.items.len();
        if proposed.cards.items.len() <= kept {
            let card = original.cards.items.iter().find(|&c| proposed.cards.get(&c.id).is_none())?;
            let mut check = original.clone();
            check.cards.remove(&card.id);
            return (check == *proposed).then_some(Self::Take(card));
        }
        let (before, back) = proposed.cards.items.split_at(kept);
        let first = back.first()?;
        let mut last = original.cards.made;
        for card in back {
            let number = card.id.parse::<u64>().ok().filter(|number| *number > last)?;
            if card.plugin != first.plugin || card.widget != first.widget {
                return None;
            }
            last = number;
        }
        (before == original.cards.items
            && proposed.cards.made == last
            && !original.cards.has(&first.plugin, &first.widget))
        .then_some(Self::Back(back))
    }

    fn card(self) -> Option<&'a Card> {
        match self {
            Self::Add(card) | Self::Remove(card) | Self::Switch(card) | Self::Take(card) => Some(card),
            Self::Back(cards) => cards.first(),
        }
    }

    fn between(original: &'a Saved, proposed: &'a Saved) -> Option<Self> {
        let mut check = original.clone();
        let cards = &mut check.cards;
        let change = if let Some(card) = proposed.cards.items.get(cards.items.len()) {
            if cards.has(&card.plugin, &card.widget) || proposed.cards.made <= cards.made {
                return None;
            }
            cards.made = proposed.cards.made - 1;
            cards.add(&card.plugin, &card.widget, Default::default(), Frame::default())?;
            Self::Add(card)
        } else {
            let card = original.cards.items.iter().find(|&c| proposed.cards.get(&c.id) != Some(c))?;
            if proposed.cards.get(&card.id).is_some() {
                cards.set_click_through(&card.id, !card.click_through);
                Self::Switch(card)
            } else {
                cards.items.retain(|c| c.plugin != card.plugin || c.widget != card.widget);
                Self::Remove(card)
            }
        };
        (check == *proposed).then_some(change)
    }

    fn accepts(self, original: &Saved, current: &Saved, raw: Option<&Value>) -> bool {
        let cards = &current.cards;
        match self {
            Self::Add(card) => !cards.has(&card.plugin, &card.widget) && cards.get(&card.id).is_none(),
            Self::Switch(before) => {
                let Some(now) = cards.get(&before.id) else { return false };
                numbered(raw, &before.id) && same_instance(before, now)
            }
            Self::Take(before) => cards.get(&before.id)
                .is_none_or(|now| numbered(raw, &before.id) && same_instance(before, now)),
            Self::Back(back) => cards.items.len() + back.len() <= MOST
                && back.iter().all(|card| {
                    !cards.has(&card.plugin, &card.widget)
                        && card.id.parse::<u64>().is_ok_and(|number| number > cards.made)
                }),
            Self::Remove(card) => group::accepts(card, original, current, raw),
        }
    }
}

pub(super) fn save_widget(
    kept: &Preferences,
    kernel: &Kernel,
    original: &Saved,
    proposed: &Saved,
    expected: Option<&PluginState>,
) -> Result<DesktopSave, String> {
    let Some(edit) = WidgetEdit::between(original, proposed) else {
        return Ok(DesktopSave::Conflict);
    };
    guarded(kept, kernel, original, proposed, expected, edit)
}

pub(super) fn save_undo(
    desk: &Desk,
    original: &Saved,
    proposed: &Saved,
    expected: &PluginState,
) -> Result<DesktopSave, String> {
    let (Some(edit), Some(kernel)) = (WidgetEdit::undoing(original, proposed), desk.plugin_kernel()) else {
        return Ok(DesktopSave::Conflict);
    };
    guarded(&desk.kept, &kernel, original, proposed, Some(expected), edit)
}

fn guarded(
    kept: &Preferences,
    kernel: &Kernel,
    original: &Saved,
    proposed: &Saved,
    expected: Option<&PluginState>,
    edit: WidgetEdit<'_>,
) -> Result<DesktopSave, String> {
    let Some(card) = edit.card() else {
        return Ok(DesktopSave::Conflict);
    };
    let restoring = matches!(edit, WidgetEdit::Switch(before) if before.click_through);
    kernel.with_desktop_widget(&card.plugin, &card.widget, expected, restoring, || {
        commit(kept, original, proposed, Some(edit))
    }).now_or_never().flatten().unwrap_or(Ok(DesktopSave::Conflict))
}

fn commit(
    kept: &Preferences,
    original: &Saved,
    proposed: &Saved,
    widget: Option<WidgetEdit<'_>>,
) -> Result<DesktopSave, String> {
    kept.edit(|parts| {
        let current = read(parts.get(DESKTOP))?;
        if widget.is_some_and(|edit| !edit.accepts(original, &current, parts.get(DESKTOP))) {
            return Ok(DesktopSave::Conflict);
        }
        let merged = merge(original, &current, proposed)?;
        if let Some(WidgetEdit::Remove(card)) = widget
            && (merged.conflict || merged.desktop.cards.has(&card.plugin, &card.widget))
        {
            return Ok(DesktopSave::Conflict);
        }
        let changed = merged.desktop != current;
        if changed {
            write(parts, &current, &merged.desktop)?;
        }
        Ok(if merged.conflict {
            DesktopSave::Conflict
        } else if changed {
            DesktopSave::Saved
        } else {
            DesktopSave::Unchanged
        })
    })
}

#[cfg(test)]
mod tests;
