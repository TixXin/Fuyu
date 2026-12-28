mod snapshot;
#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_shell_core::settings::Preset;
use serde_json::{Map, Value};

use self::ThemeError::{ChangedAfterWrite, Conflict, InvalidData, WriteFailed};
use super::{Desk, ISLAND, LOOK};
use snapshot::{Change, State::{After, Before}};
pub use snapshot::ThemeSnapshot;

type Fields = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThemeError {
    Unavailable,
    InvalidData,
    InvalidPreset,
    Conflict,
    WriteFailed,
    ChangedAfterWrite,
}

pub struct ThemeRequest {
    original: ThemeSnapshot,
    preset: Preset,
}

pub enum ThemeSave {
    Saved(ThemeUndo),
    Unchanged,
    Undone,
}

#[must_use]
pub struct ThemeReceipt {
    pub result: Result<ThemeSave, ThemeError>,
    pub latest: Result<ThemeSnapshot, ThemeError>,
}

pub struct ThemeUndo {
    kept: Preferences,
    changes: Vec<Change>,
    created: Vec<&'static str>,
}

fn read(kept: &Preferences) -> Result<ThemeSnapshot, ThemeError> {
    kept.edit(|parts| Ok(ThemeSnapshot::read(parts))).map_err(|_| InvalidData)?
}

impl Desk {
    pub fn read_theme(&self) -> Result<ThemeSnapshot, ThemeError> {
        read(&self.kept)
    }

    pub fn edit_theme(&self, request: ThemeRequest) -> ThemeReceipt {
        let ThemeRequest { original, preset } = request;
        let changes = match original.changes(&preset) {
            Ok(changes) => changes,
            Err(error) => return ThemeReceipt { result: Err(error), latest: self.read_theme() },
        };
        if changes.is_empty() {
            let latest = self.read_theme();
            let result = match &latest {
                Ok(now) if now == &original => Ok(ThemeSave::Unchanged),
                Ok(_) => Err(Conflict),
                Err(error) => Err(*error),
            };
            return ThemeReceipt { result, latest };
        }
        let written = write(&self.kept, Action::Apply(&original), &changes);
        let latest = self.read_theme();
        let result = written.and_then(|created| {
            if !latest.as_ref().is_ok_and(|now| now.applied(original, &changes)) {
                return Err(ChangedAfterWrite);
            }
            Ok(ThemeSave::Saved(ThemeUndo { kept: self.kept.clone(), changes, created }))
        });
        ThemeReceipt { result, latest }
    }
}

impl ThemeUndo {
    pub fn is_current(&self, latest: &ThemeSnapshot) -> bool {
        latest.matches(&self.changes, After)
    }

    pub fn undo(self) -> ThemeReceipt {
        let written = write(&self.kept, Action::Undo(self.created), &self.changes);
        let latest = read(&self.kept);
        let result = written.and_then(|_| {
            if latest.as_ref().is_ok_and(|now| now.matches(&self.changes, Before)) {
                Ok(ThemeSave::Undone)
            } else {
                Err(ChangedAfterWrite)
            }
        });
        ThemeReceipt { result, latest }
    }
}

enum Action<'a> {
    Apply(&'a ThemeSnapshot),
    Undo(Vec<&'static str>),
}

fn write(
    kept: &Preferences,
    action: Action<'_>,
    changes: &[Change],
) -> Result<Vec<&'static str>, ThemeError> {
    kept.edit(|parts| {
        let current = match ThemeSnapshot::read(parts) {
            Ok(current) => current,
            Err(error) => return Ok(Err(error)),
        };
        let (target, created) = match action {
            Action::Apply(original) => {
                if &current != original {
                    return Ok(Err(Conflict));
                }
                let created = [LOOK, ISLAND].into_iter()
                    .filter(|part| !parts.contains_key(*part) && changes.iter().any(|c| c.part == *part))
                    .collect();
                (After, created)
            }
            Action::Undo(created) => {
                if !current.matches(changes, After) {
                    return Ok(Err(Conflict));
                }
                (Before, created)
            }
        };
        for change in changes {
            let part = parts.entry(change.part).or_insert_with(|| Value::Object(Fields::new()));
            let fields = part.as_object_mut().ok_or("invalid theme section")?;
            if let Some(value) = change.value(target) {
                fields.insert(change.key.to_owned(), value.clone());
            } else {
                fields.remove(change.key);
            }
        }
        if matches!(target, Before) {
            for part in &created {
                if parts.get(*part).and_then(Value::as_object).is_some_and(Fields::is_empty) {
                    parts.remove(*part);
                }
            }
        }
        Ok(Ok(created))
    }).map_err(|_| WriteFailed)?
}
