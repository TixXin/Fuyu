mod apps;
mod fields;
mod feedback;
mod gesture;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use app_kit::form::Value as Input;
use app_shell_core::{bar::items::Placement, settings::IslandSettings};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Desk, ISLAND, WINGS};
use crate::{BarItemsSave, BehaviorError, BehaviorSnapshot, Facts, Source, row::PREFIX};
use IslandError::{Conflict, Invalid, Unavailable, WriteFailed};
pub(crate) use feedback::Failure;
pub use feedback::IslandFailures;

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
    desk.kept.get::<Value>(ISLAND).map(|v| v.unwrap_or_else(|| json!({}))).map_err(|_| Invalid)
}

pub(super) fn read(desk: &Desk) -> IslandSnapshot {
    for _ in 0..3 {
        let Ok(value) = raw(desk) else { break };
        if let Ok(settings) = IslandSettings::deserialize(&value) {
            return IslandSnapshot { shown: settings.cleaned(), trouble: None, raw: Ok(value) };
        }
        let (shown, trouble) = desk.island();
        if raw(desk).as_ref() == Ok(&value) {
            return IslandSnapshot { shown, trouble, raw: Ok(value) };
        }
    }
    IslandSnapshot::unavailable(desk.island())
}

pub struct IslandEdit {
    op: Operation,
    wings: Option<[bool; 2]>,
}

enum Operation {
    Fields(fields::Patch),
    Rule(Box<apps::Rule>),
    List(apps::List),
    Bar {
        before: Vec<Placement>,
        after: Vec<Placement>,
        reset: Option<String>,
    },
}

impl IslandEdit {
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
            Operation::List(apps::List::new(raw, shown, proposed, path)?)
        } else if path.starts_with("scenes.apps.") {
            Operation::Rule(Box::new(apps::Rule::new(raw, shown, proposed, path)?))
        } else {
            Operation::Fields(fields::Patch::new(raw, shown, proposed, facts, key, value)?)
        };
        Ok(Self { op, wings: path.starts_with("wing_page/").then_some(sides) })
    }

    pub(crate) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        match &self.op {
            Operation::Fields(patch) => patch.apply(raw),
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
            Operation::Fields(patch) => patch.current(raw),
            Operation::Rule(rule) => rule.current(raw),
            Operation::List(list) => list.current(raw),
            Operation::Bar { after, .. } => placements(raw).as_ref() == Ok(after),
        }
    }

    pub(crate) fn slots(&self) -> Vec<(Vec<String>, bool)> {
        match &self.op {
            Operation::Fields(patch) => patch.slots(),
            Operation::Rule(rule) => rule.slots(),
            Operation::List(list) => vec![(vec!["scenes".into(), list.name.into()], true)],
            Operation::Bar { .. } => vec![(vec!["bar_items".into()], true)],
        }
    }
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
        Operation::Fields(patch) if let Some((key, input)) = &patch.behavior => {
            let snapshot = desk.read_behavior().map_err(behavior_error)?;
            patch.check_behavior(&snapshot, &raw(desk)?)?;
            desk.edit_behavior(&snapshot, key, input).result.map_err(behavior_error)?;
        }
        _ => {
            desk.kept.edit(|parts| {
                if let Some(sides) = edit.wings
                    && let Err(error) = check_sides(parts.get(WINGS), sides)
                {
                    return Ok(Err(error));
                }
                let mut next = parts.get(ISLAND).cloned().unwrap_or_else(|| json!({}));
                if let Err(error) = edit.apply(&mut next) {
                    return Ok(Err(error));
                }
                if parts.contains_key(ISLAND) || next != json!({}) {
                    parts.insert(ISLAND.into(), next);
                }
                Ok(Ok(()))
            }).map_err(|_| WriteFailed)??;
        }
    }
    if !edit.current(&raw(desk)?) {
        return Err(Conflict);
    }
    Ok(None)
}
