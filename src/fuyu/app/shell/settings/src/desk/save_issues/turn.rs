use std::sync::{Arc, MutexGuard, TryLockError, atomic::{AtomicBool, Ordering}};

use app_shell_core::settings::IslandSettings;
use serde_json::Value;

use super::{SaveChanges, SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveSnapshot, SaveTarget, SaveWindow, State};
use crate::{IslandSnapshot, Source};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnField {
    Arrows,
    Swipe,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnValue {
    Missing,
    Stored(bool),
    Invalid,
    Unreadable,
}

impl TurnField {
    pub fn key(self) -> &'static str {
        match self {
            Self::Arrows => "island/arrows",
            Self::Swipe => "island/swipe",
        }
    }

    pub fn default_value(self) -> bool {
        let defaults = IslandSettings::default();
        match self {
            Self::Arrows => defaults.arrows,
            Self::Swipe => defaults.swipe,
        }
    }

    pub fn read(self, snapshot: &IslandSnapshot) -> TurnValue {
        let Ok(raw) = &snapshot.raw else { return TurnValue::Unreadable };
        let Some(island) = raw.as_object() else { return TurnValue::Invalid };
        let (name, shown) = match self {
            Self::Arrows => ("arrows", snapshot.shown.arrows),
            Self::Swipe => ("swipe", snapshot.shown.swipe),
        };
        match island.get(name) {
            None if shown == self.default_value() => TurnValue::Missing,
            Some(Value::Bool(on)) if *on == shown => TurnValue::Stored(*on),
            Some(Value::Bool(_)) | None => TurnValue::Unreadable,
            Some(_) => TurnValue::Invalid,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnAction {
    Change(bool),
    Undo(Option<bool>),
}

impl TurnAction {
    pub fn target(self) -> TurnValue {
        match self {
            Self::Change(on) | Self::Undo(Some(on)) => TurnValue::Stored(on),
            Self::Undo(None) => TurnValue::Missing,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnChange {
    pub field: TurnField,
    pub original: TurnValue,
    pub action: TurnAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnReceipt {
    Rejected,
    Unchanged,
    Written,
    ChangedAfterWrite,
    UnverifiedAfterWrite,
    Unknown,
    Cancelled,
}

impl TurnReceipt {
    fn checked(self, change: TurnChange, latest: &IslandSnapshot) -> Self {
        if !matches!(self, Self::Written | Self::UnverifiedAfterWrite) {
            return self;
        }
        match change.field.read(latest) {
            TurnValue::Unreadable | TurnValue::Invalid => Self::UnverifiedAfterWrite,
            now if now != change.action.target() => Self::ChangedAfterWrite,
            _ => self,
        }
    }

    pub(super) fn outcome(self) -> SaveOutcome {
        match self {
            Self::Rejected => SaveOutcome::NotWritten,
            Self::ChangedAfterWrite | Self::UnverifiedAfterWrite => SaveOutcome::NeedsCheck,
            Self::Unknown => SaveOutcome::Unknown,
            Self::Unchanged | Self::Written => SaveOutcome::Saved,
            Self::Cancelled => SaveOutcome::Cancelled,
        }
    }
}

impl SaveId {
    pub fn turn_receipt(&self) -> Option<TurnReceipt> {
        self.0.completion.get()?.turn
    }
}

impl SaveIssue {
    pub fn turn(&self) -> Option<TurnChange> {
        match self.target {
            SaveTarget::Turn(change) => Some(change),
            _ => None,
        }
    }
}

impl SaveChanges {
    pub(crate) fn other_revisions(&self) -> (u64, u64) {
        (self.seen.other_completed, self.seen.other_reload)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TurnBusy;

impl SaveWindow {
    pub fn begin_turn(&self, original: &IslandSnapshot, field: TurnField, action: TurnAction) -> Result<TurnRequest, TurnBusy> {
        let change = TurnChange { field, original: field.read(original), action };
        let state = self.issues.try_state()?;
        let request = self.begin_locked(state, SaveTarget::Turn(change), None);
        Ok(TurnRequest { request, change })
    }

    pub fn owns_turn(&self, id: &SaveId, field: TurnField) -> Result<bool, TurnBusy> {
        let state = self.issues.try_state()?;
        Ok(id.window() == self.generation && !id.superseded()
            && state.view.snapshot.entries.iter().any(|entry| {
                entry.id == *id && entry.turn().is_some_and(|change| change.field == field)
            }))
    }
}

impl SaveIssues {
    fn try_state(&self) -> Result<MutexGuard<'_, State>, TurnBusy> {
        match self.0.state.try_lock() {
            Ok(state) => Ok(state),
            Err(TryLockError::Poisoned(error)) => Ok(error.into_inner()),
            Err(TryLockError::WouldBlock) => Err(TurnBusy),
        }
    }

    pub(crate) fn read_turns(&self, source: &dyn Source) -> Option<[TurnValue; 2]> {
        let log = source.save_issues()?;
        if !Arc::ptr_eq(&self.0, &log.0) {
            return None;
        }
        if let Some(desk) = source.review_desk() {
            if !Arc::ptr_eq(&self.0, &desk.save_issues.0) {
                return None;
            }
            if desk.kept.edit(|_| Ok(())).is_err() {
                return Some([TurnValue::Unreadable; 2]);
            }
        }
        let snapshot = source.island_snapshot();
        Some([TurnField::Arrows, TurnField::Swipe].map(|field| field.read(&snapshot)))
    }

    pub(crate) fn try_showing(&self, shown: &Arc<SaveSnapshot>) -> Result<bool, TurnBusy> {
        self.try_state().map(|state| Arc::ptr_eq(shown, &state.view.snapshot))
    }

    pub(crate) fn showing(&self, shown: &Arc<SaveSnapshot>) -> bool {
        self.try_showing(shown).unwrap_or(false)
    }

    pub(crate) fn is_showing_waiting(&self, shown: &Arc<SaveSnapshot>) -> bool {
        Arc::ptr_eq(shown, &self.0.lock().view.snapshot)
    }

    fn acknowledge_turn_state(&self, state: MutexGuard<'_, State>, shown: &Arc<SaveSnapshot>, id: &SaveId) -> bool {
        if !Arc::ptr_eq(shown, &state.view.snapshot) || shown.omitted_pending > 0 {
            return false;
        }
        let Some(entry) = shown.entries.iter().find(|entry| entry.id == *id) else { return false };
        if entry.turn().is_none() || !entry.outcome.is_some_and(SaveOutcome::needs_attention)
            || shown.entries.iter().any(|other| other.outcome.is_none() && entry.target.same_field(&other.target))
        {
            return false;
        }
        self.acknowledge_locked(state, id)
    }

    pub(crate) fn try_acknowledge_turn(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> Result<bool, TurnBusy> {
        let state = self.try_state()?;
        Ok(self.acknowledge_turn_state(state, shown, id))
    }

    pub(crate) fn acknowledge_turn_waiting(&self, shown: &Arc<SaveSnapshot>, id: &SaveId, active: &AtomicBool) -> bool {
        if !active.load(Ordering::Acquire) {
            return false;
        }
        let state = self.0.lock();
        if !active.swap(false, Ordering::AcqRel) {
            return false;
        }
        self.acknowledge_turn_state(state, shown, id)
    }

    pub(super) fn acknowledge_turn(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> bool {
        self.try_acknowledge_turn(shown, id).unwrap_or(false)
    }
}

#[must_use]
pub struct TurnRequest {
    request: SaveRequest,
    change: TurnChange,
}

impl TurnRequest {
    pub fn id(&self) -> SaveId {
        self.request.id()
    }

    pub fn finish(self, receipt: TurnReceipt, latest: &IslandSnapshot) {
        let checked = receipt.checked(self.change, latest);
        self.complete(checked);
    }

    pub fn cancel(self) {
        self.complete(TurnReceipt::Cancelled);
    }

    fn complete(mut self, receipt: TurnReceipt) {
        self.request.turn = Some(receipt);
        self.request.complete(receipt.outcome(), None);
    }
}

#[cfg(test)]
mod tests;
