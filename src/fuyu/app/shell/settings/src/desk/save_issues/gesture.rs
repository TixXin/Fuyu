use std::sync::Arc;

use app_shell_core::bar::gestures::Gesture;
use serde_json::Value;

use super::{SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveSnapshot, SaveTarget};
use crate::{IslandSnapshot, Source};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GestureField {
    Double,
    Middle,
    Up,
    Down,
}

impl GestureField {
    pub(crate) const ALL: [Self; 4] = [Self::Double, Self::Middle, Self::Up, Self::Down];

    pub(crate) fn key(self) -> &'static str {
        match self {
            Self::Double => "island/gestures.double_click",
            Self::Middle => "island/gestures.middle_click",
            Self::Up => "island/gestures.wheel_up",
            Self::Down => "island/gestures.wheel_down",
        }
    }

    pub(crate) fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|field| field.key() == key)
    }

    pub(crate) fn name(self) -> &'static str {
        self.key().strip_prefix("island/gestures.").unwrap()
    }

    pub(crate) fn binding(self, snapshot: &IslandSnapshot) -> Result<Option<&str>, GestureValue> {
        let raw = snapshot.raw.as_ref().ok().and_then(Value::as_object).ok_or(GestureValue::Unreadable)?;
        let part = match raw.get("gestures") {
            Some(Value::Object(part)) => part.get(self.name()),
            Some(_) => return Err(GestureValue::Unreadable),
            None => None,
        };
        let gestures = &snapshot.shown.gestures;
        let shown = match self {
            Self::Double => &gestures.double_click,
            Self::Middle => &gestures.middle_click,
            Self::Up => &gestures.wheel_up,
            Self::Down => &gestures.wheel_down,
        };
        match part {
            None if *shown == Gesture::Nothing => Ok(None),
            Some(Value::String(value)) if *value == shown.name() && Gesture::from_name(value) == *shown => Ok(Some(value)),
            Some(Value::String(value)) if Gesture::from_name(value).name() != *value => Err(GestureValue::Unknown),
            _ => Err(GestureValue::Unreadable),
        }
    }

    pub(crate) fn read(self, snapshot: &IslandSnapshot) -> GestureValue {
        self.binding(snapshot).map_or_else(|reason| reason, GestureValue::of)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GestureValue {
    Missing,
    Nothing,
    Toggle,
    VolumeUp,
    VolumeDown,
    PlayPause,
    Previous,
    Next,
    Search,
    Screenshot,
    Plugin,
    Unknown,
    Unreadable,
}

impl GestureValue {
    pub(crate) fn of(value: Option<&str>) -> Self {
        let Some(value) = value else { return Self::Missing };
        match Gesture::from_name(value) {
            Gesture::Nothing if value != "none" => Self::Unknown,
            Gesture::Nothing => Self::Nothing,
            Gesture::Toggle => Self::Toggle,
            Gesture::VolumeUp => Self::VolumeUp,
            Gesture::VolumeDown => Self::VolumeDown,
            Gesture::PlayPause => Self::PlayPause,
            Gesture::PreviousTrack => Self::Previous,
            Gesture::NextTrack => Self::Next,
            Gesture::Search => Self::Search,
            Gesture::Screenshot => Self::Screenshot,
            Gesture::Command { .. } => Self::Plugin,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GestureAction {
    Set,
    Restore,
    Undo,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GestureChange {
    pub(crate) field: GestureField,
    pub(crate) before: GestureValue,
    pub(crate) target: GestureValue,
    pub(crate) action: GestureAction,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GestureStage {
    Rejected,
    Unchanged,
    Written,
    LaterRequest,
    Changed,
    Unverified,
    Unknown,
}

impl GestureStage {
    pub(super) fn settled(self, id: &SaveId) -> Self {
        if self == Self::Written && id.superseded() { Self::LaterRequest } else { self }
    }

    pub(super) fn outcome(self) -> SaveOutcome {
        match self {
            Self::Rejected | Self::Unchanged => SaveOutcome::NotWritten,
            Self::Written => SaveOutcome::Saved,
            Self::Changed | Self::Unverified | Self::LaterRequest => SaveOutcome::NeedsCheck,
            Self::Unknown => SaveOutcome::Unknown,
        }
    }
}

impl SaveId {
    pub(crate) fn gesture_stage(&self) -> Option<GestureStage> {
        self.0.completion.get()?.gesture
    }
}

impl SaveIssue {
    pub(crate) fn gesture(&self) -> Option<GestureChange> {
        match self.target {
            SaveTarget::Gesture(change) => Some(change),
            _ => None,
        }
    }
}

impl SaveRequest {
    pub(crate) fn matches_gesture(&self, source: &dyn Source, id: Option<&SaveId>, change: GestureChange) -> bool {
        self.gesture.is_some_and(|(expected, _)| expected == change) && Some(&self.id) == id
            && !self.id.superseded() && self.issues.as_ref().is_some_and(|log| log.same_source(source))
    }

    pub(crate) fn finish_gesture(mut self, stage: GestureStage) {
        let Some((_, recorded)) = &mut self.gesture else { return };
        *recorded = stage;
        self.complete(stage.outcome(), None);
    }
}

impl SaveIssues {
    pub(crate) fn acknowledge_gesture(&self, shown: &Arc<SaveSnapshot>, id: &SaveId, change: GestureChange) -> bool {
        let Some(state) = self.0.lock_shown(shown) else { return false };
        let Some(entry) = shown.entries.iter().find(|entry| entry.id == *id && entry.gesture() == Some(change)) else {
            return false;
        };
        if !entry.outcome.is_some_and(SaveOutcome::needs_attention) || shown.omitted_pending > 0
            || shown.entries.iter().any(|other| other.outcome.is_none() && other.target.same_field(&entry.target))
        {
            return false;
        }
        self.acknowledge_locked(state, id)
    }
}
