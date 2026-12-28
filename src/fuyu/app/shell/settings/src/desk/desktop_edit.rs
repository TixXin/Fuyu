mod card;

use std::collections::BTreeSet;

use app_kernel::{Kernel, PluginState, Preferences};
use app_shell_core::desktop::{cards::Card, edit::merge, frame::Frame, settings::Saved};
use futures::FutureExt;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::DESKTOP;
pub(super) use card::save_card;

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
            || (value.get("id").is_some() && (card.id.trim().is_empty() || !ids.insert(&card.id)))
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
    if &read(Some(raw))? != next {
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
}

impl<'a> WidgetEdit<'a> {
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
            Self::Remove(group) => original.cards.items.iter()
                .filter(|card| card.plugin == group.plugin && card.widget == group.widget)
                .all(|card| cards.get(&card.id).is_none() || numbered(raw, &card.id)),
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
    let card = match edit {
        WidgetEdit::Add(card) | WidgetEdit::Remove(card) | WidgetEdit::Switch(card) => card,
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
        let changed = merged.desktop != current;
        if changed {
            write(parts, &current, &merged.desktop)?;
        }
        let remaining = matches!(widget, Some(WidgetEdit::Remove(card))
            if merged.desktop.cards.has(&card.plugin, &card.widget));
        Ok(if merged.conflict || remaining {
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
