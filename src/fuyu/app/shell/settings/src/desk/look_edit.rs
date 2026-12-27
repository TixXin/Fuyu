mod row;
#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_kit::form::Value as FormValue;
use app_shell_core::settings::LookSettings;
use serde_json::{Map, Value, json};

use self::LookError::{Conflict, InvalidData, InvalidKey, Unavailable, WriteFailed};
use super::LOOK;
use crate::look;
pub use row::LookSnapshot;

type Fields = Map<String, Value>;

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
    pub result: Result<LookSave, LookError>,
    pub latest: Result<LookSnapshot, LookError>,
}

pub struct LookUndo {
    kept: Preferences,
    key: String,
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
        Self { result: Err(Unavailable), latest: Err(Unavailable) }
    }

    fn failed(kept: &Preferences, error: LookError) -> Self {
        Self { result: Err(error), latest: read(kept) }
    }
}

fn current(parts: &Fields, name: &str) -> Result<Fields, LookError> {
    match parts.get(LOOK) {
        None => Ok(Fields::new()),
        Some(Value::Object(raw)) => Ok(row::selected(raw, name)),
        Some(_) => Err(InvalidData),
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

fn changed(before: &Fields, name: &str, proposed: &LookSettings) -> Fields {
    let defaults = json!(LookSettings::default());
    let next = json!(proposed);
    let mut after = before.clone();
    for part in row::names(name) {
        if next[part] != defaults[part] {
            after.insert(part.to_owned(), next[part].clone());
        } else if after.get(part) != defaults.get(part) {
            after.remove(part);
        }
    }
    after
}

enum Request<'a> {
    Save(&'a LookSnapshot, &'a row::Proposal),
    Undo(&'a LookUndo),
}

impl Request<'_> {
    fn target(&self, name: &str, before: &Fields) -> Result<Option<Fields>, LookError> {
        match self {
            Self::Undo(undo) if *before == undo.before => Ok(None),
            Self::Undo(undo) if *before == undo.after => Ok(Some(undo.before.clone())),
            Self::Undo(_) => Err(Conflict),
            Self::Save(original, proposed) => {
                let expected = row::selected(&original.raw, name);
                let now = row::decode(&Value::Object(before.clone()));
                if *before != expected {
                    if original.valid(name) && now.as_ref() == Ok(&proposed.settings) {
                        return Ok(None);
                    }
                    return Err(Conflict);
                }
                if now? == proposed.settings || proposed.same_form_value {
                    return Ok(None);
                }
                Ok(Some(changed(before, name, &proposed.settings)))
            }
        }
    }

    fn run(self, kept: &Preferences, key: &str) -> LookReceipt {
        let Some(name) = key.strip_prefix(look::PREFIX) else {
            return LookReceipt::failed(kept, InvalidKey);
        };
        let apply = |parts: &mut Fields| {
            let before = current(parts, name)?;
            let Some(after) = self.target(name, &before)? else { return Ok(None) };
            if after == before {
                return Ok(None);
            }
            let created = !parts.contains_key(LOOK);
            let remove_empty = matches!(&self, Self::Undo(undo) if undo.created);
            put(parts, name, &after, remove_empty)?;
            Ok(Some((before, after, created)))
        };
        let written = kept.edit(|parts| Ok(apply(parts))).unwrap_or(Err(WriteFailed));
        let latest = read(kept);
        let result = written.and_then(|change| {
            let Some((before, after, created)) = change else { return Ok(LookSave::Unchanged) };
            let now = latest.as_ref().map_err(|error| *error)?;
            if row::selected(&now.raw, name) != after {
                return Err(Conflict);
            }
            if matches!(self, Self::Undo(_)) {
                return Ok(LookSave::Undone);
            }
            Ok(LookSave::Saved(LookUndo {
                kept: kept.clone(),
                key: key.to_owned(),
                before,
                after,
                created,
            }))
        });
        LookReceipt { result, latest }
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

impl LookUndo {
    pub fn key(&self) -> &str {
        &self.key
    }

    pub fn is_current(&self, latest: &LookSnapshot) -> bool {
        self.key.strip_prefix(look::PREFIX)
            .is_some_and(|name| row::selected(&latest.raw, name) == self.after)
    }

    pub fn undo(self) -> LookReceipt {
        Request::Undo(&self).run(&self.kept, &self.key)
    }
}
