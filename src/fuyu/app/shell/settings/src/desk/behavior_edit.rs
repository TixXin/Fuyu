mod row;
#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_kit::form::Value as FormValue;
use serde_json::{Map, Value, json};

use self::BehaviorError::{Conflict, Hidden, InvalidData, Unavailable, WriteFailed};
use super::ISLAND;
pub use row::BehaviorSnapshot;
use row::{Row, fields};

type Fields = Map<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BehaviorError {
    Unavailable,
    InvalidData,
    InvalidKey,
    InvalidInput,
    NonFinite,
    OutOfRange,
    Hidden,
    Conflict,
    WriteFailed,
}

pub enum BehaviorSave {
    Saved(BehaviorUndo),
    Unchanged,
    Undone,
}

#[must_use]
pub struct BehaviorReceipt {
    pub result: Result<BehaviorSave, BehaviorError>,
    pub latest: Result<BehaviorSnapshot, BehaviorError>,
    pub retry: Option<BehaviorRetry>,
}

impl BehaviorReceipt {
    pub(crate) fn unavailable() -> Self {
        Self { result: Err(Unavailable), latest: Err(Unavailable), retry: None }
    }
}

pub(super) fn read(kept: &Preferences) -> Result<BehaviorSnapshot, BehaviorError> {
    let raw = kept.get::<Value>(ISLAND).map_err(|_| InvalidData)?;
    BehaviorSnapshot::new(raw)
}

#[derive(Clone, Copy, Default)]
struct Created {
    island: bool,
    group: bool,
}

enum Action {
    Save { condition: Option<Value>, reset: bool },
    Undo(Created),
}

struct Write {
    kept: Preferences,
    row: Row,
    key: String,
    before: Option<Value>,
    after: Option<Value>,
    action: Action,
}

pub struct BehaviorUndo(Box<Write>);
pub struct BehaviorRetry(Box<Write>);

impl BehaviorUndo {
    pub fn key(&self) -> &str {
        &self.0.key
    }

    pub fn is_current(&self, latest: &BehaviorSnapshot) -> bool {
        latest.matches_write(self.0.row, self.0.before.as_ref()) == Ok(true)
    }

    pub fn undo(self) -> BehaviorReceipt {
        self.0.run()
    }
}

impl BehaviorRetry {
    pub fn key(&self) -> &str {
        &self.0.key
    }

    pub fn retry(self) -> BehaviorReceipt {
        self.0.run()
    }
}

pub(super) fn save(
    kept: &Preferences,
    original: &BehaviorSnapshot,
    key: &str,
    value: Option<&FormValue>,
) -> BehaviorReceipt {
    let request = Row::parse(key).and_then(|row| {
        let condition = match row.condition() {
            Some(parent) => original.raw(parent)?.cloned(),
            None => None,
        };
        Ok(Write {
            kept: kept.clone(),
            row,
            key: key.to_owned(),
            before: original.raw(row)?.cloned(),
            after: row.proposal(value)?,
            action: Action::Save { condition, reset: value.is_none() },
        })
    });
    match request {
        Ok(write) => write.run(),
        Err(error) => BehaviorReceipt { result: Err(error), latest: read(kept), retry: None },
    }
}

impl Write {
    fn needed(&self, island: Option<&Fields>) -> Result<bool, BehaviorError> {
        let Action::Save { condition, reset } = &self.action else {
            if !self.row.matches_write(island, self.before.as_ref())? {
                return Err(Conflict);
            }
            return Ok(true);
        };
        if let Some(parent) = self.row.condition() {
            let now = parent.raw(island)?;
            if now != condition.as_ref() {
                return Err(Conflict);
            }
            if !self.row.visible(now)? && !*reset {
                return Err(Hidden);
            }
        }
        let current = self.row.raw(island)?;
        let proposed = self.row.value(self.after.as_ref())?;
        let now = self.row.value(current);
        if current != self.before.as_ref() {
            if self.row.value(self.before.as_ref()).is_ok() && now.as_ref() == Ok(&proposed) {
                return Ok(false);
            }
            return Err(Conflict);
        }
        Ok(now? != proposed)
    }

    fn apply(&self, parts: &mut Fields) -> Result<Option<Created>, BehaviorError> {
        let island = fields(parts.get(ISLAND))?;
        if !self.needed(island)? {
            return Ok(None);
        }
        let (parent, leaf) = self.row.location();
        let created = Created {
            island: island.is_none(),
            group: parent.is_some_and(|name| island.is_none_or(|map| !map.contains_key(name))),
        };
        let remove = match self.action {
            Action::Undo(created) => created,
            Action::Save { .. } => Created::default(),
        };
        let island = parts.entry(ISLAND).or_insert_with(|| json!({}));
        let island = island.as_object_mut().ok_or(InvalidData)?;
        let group = match parent {
            Some(name) => island.entry(name).or_insert_with(|| json!({})).as_object_mut().ok_or(InvalidData)?,
            None => &mut *island,
        };
        match &self.after {
            Some(value) => {
                group.insert(leaf.to_owned(), value.clone());
            }
            None => {
                group.remove(leaf);
            }
        }
        if remove.group && group.is_empty() && let Some(name) = parent {
            island.remove(name);
        }
        if remove.island && island.is_empty() {
            parts.remove(ISLAND);
        }
        Ok(Some(created))
    }

    fn run(mut self) -> BehaviorReceipt {
        let written = self.kept.edit(|parts| Ok(self.apply(parts)));
        let latest = read(&self.kept);
        let Ok(written) = written else {
            return BehaviorReceipt {
                result: Err(WriteFailed),
                latest,
                retry: Some(BehaviorRetry(Box::new(self))),
            };
        };
        let result = written.and_then(|change| {
            let Some(created) = change else { return Ok(BehaviorSave::Unchanged) };
            let now = latest.as_ref().map_err(|error| *error)?;
            if matches!(self.action, Action::Undo(_)) {
                if now.raw(self.row)? != self.after.as_ref() {
                    return Err(Conflict);
                }
                return Ok(BehaviorSave::Undone);
            }
            if !now.matches_write(self.row, self.after.as_ref())? {
                return Err(Conflict);
            }
            std::mem::swap(&mut self.before, &mut self.after);
            self.action = Action::Undo(created);
            Ok(BehaviorSave::Saved(BehaviorUndo(Box::new(self))))
        });
        BehaviorReceipt { result, latest, retry: None }
    }
}
