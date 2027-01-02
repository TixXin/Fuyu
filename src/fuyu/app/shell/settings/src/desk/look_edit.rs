pub(crate) mod reset_all;
mod row;
pub(crate) mod side;
#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_kit::form::Value as FormValue;
use serde_json::{Map, Value, json};

use self::LookError::{Conflict, InvalidData, InvalidKey, Unavailable, WriteFailed};
use super::LOOK;
use crate::look;
pub use row::LookSnapshot;

type Fields = Map<String, Value>;

pub(super) fn apply_change(
    target: &mut Fields,
    before: &app_shell_core::settings::LookSettings,
    after: &app_shell_core::settings::LookSettings,
    current: Option<&app_shell_core::settings::LookSettings>,
) -> Result<(), String> {
    let expected = json!(before);
    let proposed = json!(after);
    let defaults = json!(app_shell_core::settings::LookSettings::default());
    let now = current.map(|shown| json!(shown));
    for (key, next) in proposed.as_object().ok_or_else(|| "conflict".to_owned())? {
        if expected.get(key) == Some(next) {
            continue;
        }
        if let Some(now) = &now && expected.get(key) != now.get(key) {
            return Err("conflict".into());
        }
        if defaults.get(key) == Some(next) {
            target.remove(key);
        } else {
            target.insert(key.clone(), next.clone());
        }
    }
    Ok(())
}

pub(super) fn change(kept: &Preferences, before: &app_shell_core::settings::LookSettings, after: &app_shell_core::settings::LookSettings) -> Result<(), String> {
    kept.edit(|parts| {
        let raw = parts.entry(LOOK).or_insert_with(|| json!({}));
        let shown = serde_json::from_value::<app_shell_core::settings::LookSettings>(raw.clone()).map_err(|_| "conflict".to_owned())?;
        let target = raw.as_object_mut().ok_or_else(|| "conflict".to_owned())?;
        apply_change(target, before, after, Some(&shown))
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LookError {
    Unavailable,
    InvalidData,
    InvalidKey,
    InvalidInput,
    InvalidColor,
    NonFinite,
    OutOfRange,
    Conflict,
    WriteFailed,
}

pub enum LookSave {
    Saved(LookUndo),
    Unchanged,
    Undone,
}

#[must_use]
pub struct LookReceipt {
    pub written: bool,
    pub result: Result<LookSave, LookError>,
    pub latest: Result<LookSnapshot, LookError>,
}

pub struct LookUndo {
    kept: Preferences,
    key: String,
    condition: Option<row::Condition>,
    before: Fields,
    after: Fields,
    created: bool,
}

pub(super) fn read(kept: &Preferences) -> Result<LookSnapshot, LookError> {
    match kept.get::<Value>(LOOK).map_err(|_| InvalidData)? {
        None => LookSnapshot::new(Fields::new()),
        Some(Value::Object(raw)) => LookSnapshot::new(raw),
        Some(_) => Err(InvalidData),
    }
}

impl LookReceipt {
    pub(crate) fn unavailable() -> Self {
        Self::rejected(Unavailable, Err(Unavailable))
    }

    fn failed(kept: &Preferences, error: LookError) -> Self {
        Self::rejected(error, read(kept))
    }

    pub(crate) fn rejected(error: LookError, latest: Result<LookSnapshot, LookError>) -> Self {
        Self { written: false, result: Err(error), latest }
    }
}

fn put(parts: &mut Fields, name: &str, values: &Fields, remove_empty: bool) -> Result<(), LookError> {
    let raw = parts.entry(LOOK).or_insert_with(|| json!({}));
    let raw = raw.as_object_mut().ok_or(InvalidData)?;
    for part in row::names(name) {
        if let Some(value) = values.get(part) {
            raw.insert(part.to_owned(), value.clone());
        } else {
            raw.remove(part);
        }
    }
    if remove_empty && raw.is_empty() {
        parts.remove(LOOK);
    }
    Ok(())
}

enum Request<'a> {
    Save(&'a LookSnapshot, &'a row::Proposal),
    Undo(&'a LookUndo),
}

impl Request<'_> {
    fn current(
        &self,
        parts: &Fields,
        name: &str,
        condition: Option<row::Condition>,
    ) -> Result<Fields, LookError> {
        let empty = Fields::new();
        let raw = match parts.get(LOOK) {
            None => &empty,
            Some(Value::Object(raw)) => raw,
            Some(_) => return Err(InvalidData),
        };
        if let Some(condition) = condition {
            let was_enabled = match self {
                Self::Save(original, _) => original.enabled_by(condition)?,
                Self::Undo(_) => true,
            };
            if !condition.allows(raw)? || !was_enabled {
                return Err(Conflict);
            }
        }
        Ok(row::selected(raw, name))
    }

    fn target(&self, parts: &Fields, name: &str, before: &Fields) -> Result<Option<Fields>, LookError> {
        match self {
            Self::Undo(undo) if *before == undo.before => Ok(None),
            Self::Undo(undo) if *before == undo.after => Ok(Some(undo.before.clone())),
            Self::Undo(_) => Err(Conflict),
            Self::Save(original, proposed) => {
                let stored = if matches!(proposed, row::Proposal::Reset) && name == "font"
                    && before.get("font").is_some_and(Value::is_string)
                    && let Some(face) = super::theme_edit::ThemeSnapshot::active_preset_face(parts)
                    && face != app_shell_core::settings::Face::Usual
                {
                    let mut values = Fields::new();
                    values.insert("face".into(), json!(face));
                    values
                } else {
                    proposed.stored(name)
                };
                if !original.matches_raw(name, before) {
                    if original.valid(name) && *before == stored {
                        return Ok(None);
                    }
                    return Err(Conflict);
                }
                let now = row::decode(&Value::Object(before.clone()))?;
                if let row::Proposal::Edit { settings, same_form_value } = proposed
                    && (*same_form_value || now == **settings)
                {
                    return Ok(None);
                }
                Ok(Some(stored))
            }
        }
    }

    fn run(self, kept: &Preferences, key: &str) -> LookReceipt {
        let Some(name) = key.strip_prefix(look::PREFIX) else {
            return LookReceipt::failed(kept, InvalidKey);
        };
        let condition = match &self {
            Self::Save(original, _) => original.condition(key),
            Self::Undo(undo) => undo.condition,
        };
        let apply = |parts: &mut Fields| {
            let before = self.current(parts, name, condition)?;
            let Some(after) = self.target(parts, name, &before)?.filter(|after| *after != before) else {
                return Ok((before, None));
            };
            let created = !parts.contains_key(LOOK);
            let remove_empty = matches!(&self, Self::Undo(undo) if undo.created);
            put(parts, name, &after, remove_empty)?;
            Ok((before, Some((after, created))))
        };
        let applied = kept.edit(|parts| Ok(apply(parts))).unwrap_or(Err(WriteFailed));
        let written = matches!(&applied, Ok((_, Some(_))));
        let latest = read(kept);
        let result = applied.and_then(|(before, change)| {
            let now = latest.as_ref().map_err(|error| *error)?;
            let expected = change.as_ref().map_or(&before, |(after, _)| after);
            if !now.valid(name) {
                return Err(InvalidData);
            }
            if let Some(condition) = condition && !now.enabled_by(condition)? {
                return Err(Conflict);
            }
            if !now.matches_raw(name, expected) {
                return Err(Conflict);
            }
            let Some((after, created)) = change else { return Ok(LookSave::Unchanged) };
            if matches!(self, Self::Undo(_)) {
                return Ok(LookSave::Undone);
            }
            Ok(LookSave::Saved(LookUndo {
                kept: kept.clone(),
                key: key.to_owned(),
                condition,
                before,
                after,
                created,
            }))
        });
        LookReceipt { written, result, latest }
    }
}

pub(super) fn save(
    kept: &Preferences,
    original: &LookSnapshot,
    key: &str,
    value: Option<&FormValue>,
) -> LookReceipt {
    match row::proposal(original, key, value) {
        Ok(proposed) => Request::Save(original, &proposed).run(kept, key),
        Err(error) => LookReceipt::failed(kept, error),
    }
}

impl LookSnapshot {
    pub(crate) fn target_row(&self, key: &str, value: Option<&FormValue>) -> Option<Self> {
        let name = key.strip_prefix(look::PREFIX)?;
        let proposed = row::proposal(self, key, value).ok()?;
        Self::new(proposed.stored(name)).ok()
    }
}

impl LookUndo {
    pub(crate) fn restored_row(&self) -> Option<LookSnapshot> {
        LookSnapshot::new(self.before.clone()).ok()
    }

    pub(crate) fn written_row(&self) -> Option<LookSnapshot> {
        LookSnapshot::new(self.after.clone()).ok()
    }

    pub(crate) fn restores_face(&self) -> bool {
        self.key == "look/font" && !self.before.get("font").is_some_and(Value::is_string)
    }

    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn is_current(&self, latest: &LookSnapshot) -> bool {
        self.condition.is_none_or(|condition| latest.enabled_by(condition) == Ok(true))
            && self.key.strip_prefix(look::PREFIX)
                .is_some_and(|name| latest.matches_raw(name, &self.after))
    }

    pub fn undo(self) -> LookReceipt {
        Request::Undo(&self).run(&self.kept, &self.key)
    }
}
