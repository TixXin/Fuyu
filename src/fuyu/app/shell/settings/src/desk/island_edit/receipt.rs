use app_shell_core::pages::layout::Dock;
use serde::Deserialize;
use serde_json::{Map, Value};

use super::{
    Conflict, Desk, Invalid, IslandEdit, IslandError, IslandSnapshot, Operation, Unavailable, WINGS,
    WriteFailed, check_sides, fields, read,
};

#[must_use]
#[derive(Clone, PartialEq, Eq)]
pub enum IslandReceipt {
    Rejected(IslandError),
    Unchanged,
    Written(Result<IslandAfter, IslandError>),
    Unknown(Result<(), IslandError>),
}

#[derive(Clone, PartialEq, Eq)]
pub enum IslandAfter {
    Dock { page: String, before: Option<Dock>, after: Option<Dock> },
    Gesture { name: String, before: Option<String>, after: Option<String> },
}

fn dock(value: Option<&Value>) -> Result<Option<Dock>, IslandError> {
    value.map(Dock::deserialize).transpose().map_err(|_| Invalid)
}

fn binding(value: Option<&Value>) -> Result<Option<&str>, IslandError> {
    value.map(|value| value.as_str().ok_or(Invalid)).transpose()
}

impl IslandAfter {
    fn capture(before: &Value, next: &Value, docking: bool) -> Result<Self, IslandError> {
        let path: &[&str] = if docking { &["layout", "docks"] } else { &["gestures"] };
        let empty = Map::new();
        let from = fields::at(before, path)?.and_then(Value::as_object).unwrap_or(&empty);
        let to = fields::at(next, path)?.and_then(Value::as_object).ok_or(Invalid)?;
        let key = from.keys().chain(to.keys()).find(|key| from.get(*key) != to.get(*key)).ok_or(Invalid)?;
        if docking {
            Ok(Self::Dock {
                page: key.clone(),
                before: dock(from.get(key))?,
                after: dock(to.get(key))?,
            })
        } else {
            Ok(Self::Gesture {
                name: key.clone(),
                before: binding(from.get(key))?.map(str::to_owned),
                after: binding(to.get(key))?.map(str::to_owned),
            })
        }
    }

    pub fn check(&self, latest: &IslandSnapshot) -> Result<(), IslandError> {
        let raw = latest.raw.as_ref().map_err(Clone::clone)?;
        let matches = match self {
            Self::Dock { page, after, .. } => {
                if latest.trouble.is_some() {
                    return Err(Unavailable);
                }
                dock(fields::at(raw, &["layout", "docks", page])?)? == *after
                    && latest.shown.layout.docks.get(page) == after.as_ref()
            }
            Self::Gesture { name, after, .. } => {
                binding(fields::at(raw, &["gestures", name])?)? == after.as_deref()
            }
        };
        if matches { Ok(()) } else { Err(Conflict) }
    }

    fn verify(self, desk: &Desk, edit: &IslandEdit) -> Result<Self, IslandError> {
        let latest = read(desk);
        self.check(&latest)?;
        if !edit.current(&latest.raw?) {
            return Err(Conflict);
        }
        if let Some(sides) = edit.wings {
            let wings = desk.kept.get::<Value>(WINGS).map_err(|_| Unavailable)?;
            check_sides(wings.as_ref(), sides)?;
        }
        Ok(self)
    }
}

impl Desk {
    pub fn edit_island_with_receipt(&self, edit: &IslandEdit) -> IslandReceipt {
        if !matches!(edit.op, Operation::Fields(_)) {
            return IslandReceipt::Rejected(Invalid);
        }
        let written = edit.write(self, |before, next| IslandAfter::capture(before, next, edit.wings.is_some()));
        match written {
            Err(WriteFailed) => IslandReceipt::Unknown(Err(WriteFailed)),
            Err(error) => IslandReceipt::Rejected(error),
            Ok(None) => IslandReceipt::Unchanged,
            Ok(Some(saved)) => IslandReceipt::Written(saved.verify(self, edit)),
        }
    }
}

#[cfg(test)]
mod tests;
