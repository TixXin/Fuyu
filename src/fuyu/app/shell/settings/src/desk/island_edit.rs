mod apps;
mod fields;
mod gesture;
mod receipt;
mod seat;
pub(crate) mod turn;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use app_kernel::Preferences;
use app_kit::form::Value as Input;
use app_shell_core::{bar::items::Placement, settings::IslandSettings};
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Desk, ISLAND, WINGS};
use crate::{BarItemsSave, BehaviorError, BehaviorSnapshot, Facts, Source, row::PREFIX};
use IslandError::{Conflict, Invalid, Unavailable, WriteFailed};
pub use apps::history::{AppListEdit, AppListReceipt, AppListSave, AppListUndo};
pub use receipt::{IslandAfter, IslandReceipt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IslandError {
    Unavailable,
    Invalid,
    Conflict,
    WriteFailed,
    Other(String),
}

pub struct IslandSnapshot {
    pub(crate) shown: IslandSettings,
    pub(crate) trouble: Option<String>,
    pub(crate) raw: Result<Value, IslandError>,
}

impl IslandSnapshot {
    pub(crate) fn unavailable((shown, trouble): (IslandSettings, Option<String>)) -> Self {
        Self { shown, trouble, raw: Err(Unavailable) }
    }
}

fn raw(desk: &Desk) -> Result<Value, IslandError> {
    raw_island(&desk.kept)
}

fn raw_island(kept: &Preferences) -> Result<Value, IslandError> {
    kept.get::<Value>(ISLAND).map(|v| v.unwrap_or_else(|| json!({}))).map_err(|_| Invalid)
}

pub(super) fn read(desk: &Desk) -> IslandSnapshot {
    read_island(&desk.kept)
}

fn read_island(kept: &Preferences) -> IslandSnapshot {
    let fallback = || {
        let (shown, trouble) = kept.read::<IslandSettings>(ISLAND);
        (shown.cleaned(), trouble)
    };
    for _ in 0..3 {
        let Ok(value) = raw_island(kept) else { break };
        if let Ok(settings) = IslandSettings::deserialize(&value) {
            return IslandSnapshot { shown: settings.cleaned(), trouble: None, raw: Ok(value) };
        }
        let (shown, trouble) = fallback();
        if raw_island(kept).as_ref() == Ok(&value) {
            return IslandSnapshot { shown, trouble, raw: Ok(value) };
        }
    }
    IslandSnapshot::unavailable(fallback())
}

pub struct IslandEdit {
    op: Operation,
    wings: Option<[bool; 2]>,
}

enum Operation {
    Fields(fields::Patch),
    Seat(Box<seat::Seat>),
    General(fields::Patch),
    Rule(Box<apps::Rule>),
    List(apps::List),
    Bar {
        before: Vec<Placement>,
        after: Vec<Placement>,
        reset: Option<String>,
    },
}

impl IslandEdit {
    pub(crate) fn preview_change(snapshot: &IslandSnapshot, from: &IslandSettings, to: &IslandSettings) -> Result<Self, IslandError> {
        let raw = snapshot.raw.as_ref().map_err(Clone::clone)?;
        let patch = fields::Patch::preview_change(raw, &snapshot.shown, from, to)?;
        Ok(Self { op: Operation::General(patch), wings: None })
    }

    pub(crate) fn plan(
        raw: &Value,
        shown: &IslandSettings,
        proposed: &mut IslandSettings,
        facts: &Facts,
        key: &str,
        value: &Input,
        sides: [bool; 2],
    ) -> Result<Self, IslandError> {
        let path = key.strip_prefix(PREFIX).ok_or(Invalid)?;
        if !raw.is_object() {
            return Err(Invalid);
        }
        if path == "gestures" || path.starts_with("gestures.") {
            return gesture::plan(raw, shown, proposed, key, value);
        }
        let wings = path.starts_with("wing_page/").then_some(sides);
        let op = if let Some(id) = path.strip_prefix("bar_items.") {
            if id.trim().is_empty() {
                return Err(Invalid);
            }
            if let Some(stored) = raw.get("bar_items") {
                let items = stored.as_array().ok_or(Invalid)?;
                let mut ids = std::collections::HashSet::new();
                if items.iter().any(|v| !v.get("zone").is_some_and(Value::is_string))
                    || Vec::<Placement>::deserialize(stored).as_ref().ok() != Some(&shown.bar_items)
                    || shown.bar_items.iter().any(|p| p.id.trim().is_empty() || !ids.insert(&p.id))
                {
                    return Err(Invalid);
                }
            }
            Operation::Bar {
                before: shown.bar_items.clone(),
                after: proposed.bar_items.clone(),
                reset: matches!(value, Input::Text(t) if t.is_empty()).then(|| id.to_owned()),
            }
        } else if matches!(path, "scenes.apps" | "scenes.never_fullscreen") {
            Operation::List(apps::List::new(raw, shown, proposed, path, value)?)
        } else if path.starts_with("scenes.apps.") {
            Operation::Rule(Box::new(apps::Rule::new(raw, shown, proposed, path)?))
        } else {
            let patch = fields::Patch::new(raw, shown, proposed, facts, key, value)?;
            if wings.is_some() { Operation::Fields(patch) } else { Operation::General(patch) }
        };
        Ok(Self { op, wings })
    }

    pub(crate) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        match &self.op {
            Operation::Seat(seat) => seat.apply(raw),
            Operation::Fields(patch) | Operation::General(patch) => patch.apply(raw),
            Operation::Rule(rule) => rule.apply(raw),
            Operation::List(list) => list.apply(raw),
            Operation::Bar { before, after, .. } => {
                if placements(raw)? != *before {
                    return Err(Conflict);
                }
                raw["bar_items"] = json!(after);
                Ok(())
            }
        }
    }

    pub(crate) fn current(&self, raw: &Value) -> bool {
        match &self.op {
            Operation::Seat(seat) => seat.current(raw),
            Operation::Fields(patch) | Operation::General(patch) => patch.current(raw),
            Operation::Rule(rule) => rule.current(raw),
            Operation::List(list) => list.current(raw),
            Operation::Bar { after, .. } => placements(raw).as_ref() == Ok(after),
        }
    }

    fn write<T>(
        &self,
        desk: &Desk,
        capture: impl FnOnce(&Value, &Value) -> Result<T, IslandError>,
    ) -> Result<Option<T>, IslandError> {
        write_island(&desk.kept, self.wings, false, |next| self.apply(next), |before, next, _| {
            capture(before, next)
        })
    }
}

fn write_island<T>(
    kept: &Preferences,
    wings: Option<[bool; 2]>,
    remove_empty: bool,
    apply: impl FnOnce(&mut Value) -> Result<(), IslandError>,
    capture: impl FnOnce(&Value, &Value, bool) -> Result<T, IslandError>,
) -> Result<Option<T>, IslandError> {
    let merge = |parts: &mut Map<String, Value>| {
        if let Some(sides) = wings {
            check_sides(parts.get(WINGS), sides)?;
        }
        let empty = json!({});
        let original = parts.get(ISLAND);
        let before = original.unwrap_or(&empty);
        let mut next = before.clone();
        apply(&mut next)?;
        if next == *before {
            return Ok(None);
        }
        let saved = capture(before, &next, original.is_none())?;
        if remove_empty && next == empty {
            parts.remove(ISLAND);
        } else {
            parts.insert(ISLAND.into(), next);
        }
        Ok(Some(saved))
    };
    kept.edit(|parts| Ok(merge(parts))).map_err(|_| WriteFailed)?
}

fn placements(raw: &Value) -> Result<Vec<Placement>, IslandError> {
    let map = raw.as_object().ok_or(Invalid)?;
    map.get("bar_items").map(Vec::<Placement>::deserialize).transpose()
        .map(Option::unwrap_or_default).map_err(|_| Invalid)
}

fn check_sides(raw: Option<&Value>, sides: [bool; 2]) -> Result<(), IslandError> {
    for (side, expected) in ["left", "right"].into_iter().zip(sides) {
        let actual = raw.map(|v| fields::at(v, &[side, "on"])).transpose()?.flatten();
        let on = actual.map(|value| value.as_bool().ok_or(Invalid)).transpose()?.unwrap_or(false);
        if on != expected {
            return Err(Conflict);
        }
    }
    Ok(())
}

fn behavior_error(error: BehaviorError) -> IslandError {
    match error {
        BehaviorError::Conflict | BehaviorError::Hidden => Conflict,
        BehaviorError::WriteFailed => WriteFailed,
        BehaviorError::Unavailable => Unavailable,
        _ => Invalid,
    }
}

pub(super) fn save(desk: &Desk, edit: &IslandEdit) -> Result<Option<PathBuf>, IslandError> {
    match &edit.op {
        Operation::Seat(seat) => {
            return seat.guarded(desk, || {
                edit.write(desk, |_, _| Ok(()))?.ok_or(Conflict)?;
                Ok(None)
            });
        }
        Operation::Bar { before, after, reset } => {
            let result = match reset {
                Some(id) => desk.reset_bar_item(before, id),
                None => desk.set_bar_items(before, after),
            };
            match result {
                Ok(BarItemsSave::Conflict) => return Err(Conflict),
                Err(_) if placements(&raw(desk)?).is_err() => return Err(Invalid),
                Err(why) if why == "reset would discard unknown bar item fields" => return Err(Conflict),
                Err(_) => return Err(WriteFailed),
                _ => {}
            }
        }
        Operation::General(patch) if let Some((key, input)) = &patch.behavior => {
            let snapshot = desk.read_behavior().map_err(behavior_error)?;
            patch.check_behavior(&snapshot, &raw(desk)?)?;
            desk.edit_behavior(&snapshot, key, input).result.map_err(behavior_error)?;
        }
        _ => edit.write(desk, |_, _| Ok(())).map(drop)?,
    }
    if !edit.current(&raw(desk)?) {
        return Err(Conflict);
    }
    Ok(None)
}
