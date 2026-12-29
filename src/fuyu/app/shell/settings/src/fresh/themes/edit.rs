#[path = "snapshot.rs"]
mod snapshot;

use app_kernel::Preferences;
use serde_json::{Map, Value};

use self::ThemeError::{ChangedAfterWrite, Conflict, InvalidData, Unavailable, WriteFailed};
use super::{Desk, ISLAND, LOOK};
pub(crate) use snapshot::Dress;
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
    dress: Dress,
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

impl ThemeReceipt {
    pub(crate) fn unavailable() -> Self {
        Self { result: Err(Unavailable), latest: Err(Unavailable) }
    }
}

pub struct ThemeUndo {
    kept: Preferences,
    dress: Dress,
    before: Fields,
    after: Fields,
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
        let ThemeRequest { original, dress } = request;
        let before = original.selected(dress);
        let after = match original.proposed(dress) {
            Ok(fields) => fields,
            Err(error) => return ThemeReceipt { result: Err(error), latest: self.read_theme() },
        };
        let written = write(&self.kept, dress, &before, &after, &[]);
        let latest = self.read_theme();
        let result = written.and_then(|created| {
            if before == after {
                return match &latest {
                    Ok(now) if now.matches(dress, &before) => Ok(ThemeSave::Unchanged),
                    Ok(_) => Err(Conflict),
                    Err(error) => Err(*error),
                };
            }
            let undo = ThemeUndo { kept: self.kept.clone(), dress, before, after, created };
            if !latest.as_ref().is_ok_and(|now| undo.is_current(now)) {
                return Err(ChangedAfterWrite);
            }
            Ok(ThemeSave::Saved(undo))
        });
        ThemeReceipt { result, latest }
    }
}

impl ThemeUndo {
    pub fn is_current(&self, latest: &ThemeSnapshot) -> bool {
        latest.matches(self.dress, &self.after)
    }

    pub fn undo(self) -> ThemeReceipt {
        let written = write(&self.kept, self.dress, &self.after, &self.before, &self.created);
        let latest = read(&self.kept);
        let result = written.and_then(|_| {
            if latest.as_ref().is_ok_and(|now| now.matches(self.dress, &self.before)) {
                Ok(ThemeSave::Undone)
            } else {
                Err(ChangedAfterWrite)
            }
        });
        ThemeReceipt { result, latest }
    }
}

fn write(
    kept: &Preferences,
    dress: Dress,
    before: &Fields,
    after: &Fields,
    remove_empty: &[&'static str],
) -> Result<Vec<&'static str>, ThemeError> {
    kept.edit(|parts| {
        let current = match ThemeSnapshot::read(parts) {
            Ok(current) => current,
            Err(error) => return Ok(Err(error)),
        };
        if !current.matches(dress, before) {
            return Ok(Err(Conflict));
        }
        let missing = [LOOK, ISLAND].map(|part| !parts.contains_key(part));
        snapshot::replace(parts, dress, before, after)?;
        for part in remove_empty {
            if parts.get(*part).and_then(Value::as_object).is_some_and(Fields::is_empty) {
                parts.remove(*part);
            }
        }
        let created = [LOOK, ISLAND].into_iter().zip(missing)
            .filter_map(|(part, absent)| (absent && parts.contains_key(part)).then_some(part)).collect();
        Ok(Ok(created))
    }).map_err(|_| WriteFailed)?
}
