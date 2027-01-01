use std::path::PathBuf;

use super::{Invalid, IslandEdit, IslandError, IslandSnapshot, Operation, Unavailable, fields};
use crate::{SaveId, SaveWindow, Source, TurnAction, TurnChange, TurnField, TurnReceipt, TurnRequest, TurnValue};

#[cfg(test)]
mod tests;

impl TurnField {
    pub(crate) fn from_key(key: &str) -> Option<Self> {
        [Self::Arrows, Self::Swipe].into_iter().find(|field| field.key() == key)
    }

    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Arrows => "arrows",
            Self::Swipe => "swipe",
        }
    }
}

impl TurnValue {
    pub(crate) fn stored(self) -> Result<Option<bool>, IslandError> {
        match self {
            Self::Missing => Ok(None),
            Self::Stored(on) => Ok(Some(on)),
            Self::Invalid => Err(Invalid),
            Self::Unreadable => Err(Unavailable),
        }
    }
}

pub(crate) struct TurnEdit {
    edit: IslandEdit,
    change: TurnChange,
    request: TurnRequest,
}

pub(crate) struct TurnSave {
    pub id: SaveId,
    pub change: TurnChange,
    pub latest: IslandSnapshot,
    pub result: Result<Option<PathBuf>, IslandError>,
}

impl TurnEdit {
    pub(crate) fn begin(
        owner: &SaveWindow, snapshot: &IslandSnapshot, field: TurnField, action: TurnAction,
    ) -> Result<Self, IslandError> {
        let original = field.read(snapshot);
        let patch = fields::Patch::turn(field.name(), original.stored()?, action.target().stored()?);
        let edit = IslandEdit { op: Operation::General(patch), wings: None };
        let request = owner.begin_turn(snapshot, field, action).map_err(|_| Unavailable)?;
        Ok(Self { edit, change: TurnChange { field, original, action }, request })
    }

    pub(crate) fn id(&self) -> SaveId {
        self.request.id()
    }

    pub(crate) fn save(self, source: &dyn Source) -> TurnSave {
        let id = self.id();
        let desk = source.review_desk();
        let (receipt, result) = if let Some(desk) = desk {
            match self.edit.write(desk, |_, _| Ok(())) {
                Ok(None) => (TurnReceipt::Unchanged, Ok(None)),
                Ok(Some(())) => (TurnReceipt::Written, Ok(None)),
                Err(error) => (TurnReceipt::Rejected, Err(error)),
            }
        } else {
            let result = source.edit_island(&self.edit);
            let receipt = match &result {
                Err(Unavailable | Invalid) => TurnReceipt::Rejected,
                Ok(_) if self.change.original == self.change.action.target() => TurnReceipt::Unchanged,
                _ => TurnReceipt::Unknown,
            };
            (receipt, result)
        };
        let latest = if desk.is_some_and(|desk| desk.kept.edit(|_| Ok(())).is_err()) {
            IslandSnapshot::unavailable(source.island())
        } else {
            source.island_snapshot()
        };
        self.request.finish(receipt, &latest);
        TurnSave { id, change: self.change, latest, result }
    }
}
