use app_kit::form::Value as FormValue;
use app_shell_core::{
    open::collapse::{CollapseMode, Trigger},
    settings::{IslandSettings, MAX_CLOSE_DELAY_MS, MAX_OPEN_DELAY_MS},
};
use gpui::SharedString;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    BehaviorError,
    BehaviorError::{InvalidData, InvalidInput, InvalidKey, NonFinite, OutOfRange},
    Fields,
};
use crate::row::{PREFIX, key};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Row {
    Trigger,
    OpenDelay,
    Files,
    Collapse,
    CloseDelay,
    Quiet,
}

const ROWS: [Row; 6] = [
    Row::Trigger, Row::OpenDelay, Row::Files, Row::Collapse, Row::CloseDelay, Row::Quiet,
];

impl Row {
    fn path(self) -> &'static str {
        match self {
            Self::Trigger => "trigger",
            Self::OpenDelay => "open_delay_ms",
            Self::Files => "opens_for_files",
            Self::Collapse => "collapse",
            Self::CloseDelay => "close_delay_ms",
            Self::Quiet => "scenes.quiet_in_fullscreen",
        }
    }

    pub(super) fn parse(key: &str) -> Result<Self, BehaviorError> {
        let path = key.strip_prefix(PREFIX).ok_or(InvalidKey)?;
        ROWS.into_iter().find(|row| row.path() == path).ok_or(InvalidKey)
    }

    pub(super) fn location(self) -> (Option<&'static str>, &'static str) {
        match self.path().split_once('.') {
            Some((parent, leaf)) => (Some(parent), leaf),
            None => (None, self.path()),
        }
    }

    fn group(self, island: Option<&Fields>) -> Result<Option<&Fields>, BehaviorError> {
        match self.location().0 {
            Some(name) => fields(island.and_then(|map| map.get(name))),
            None => Ok(island),
        }
    }

    pub(super) fn raw(self, island: Option<&Fields>) -> Result<Option<&Value>, BehaviorError> {
        Ok(self.group(island)?.and_then(|map| map.get(self.location().1)))
    }

    pub(super) fn matches_write(
        self,
        island: Option<&Fields>,
        expected: Option<&Value>,
    ) -> Result<bool, BehaviorError> {
        Ok(self.group(island)?.is_some_and(|group| group.get(self.location().1) == expected))
    }

    pub(super) fn condition(self) -> Option<Self> {
        match self {
            Self::OpenDelay => Some(Self::Trigger),
            Self::CloseDelay => Some(Self::Collapse),
            _ => None,
        }
    }

    pub(super) fn visible(self, condition: Option<&Value>) -> Result<bool, BehaviorError> {
        match self.condition() {
            Some(row) => match row.value(condition)? {
                FormValue::Text(name) => Ok(!matches!(name.as_ref(), "click" | "manual")),
                _ => Err(InvalidData),
            },
            None => Ok(true),
        }
    }

    fn usual(self) -> Value {
        let defaults = IslandSettings::default();
        match self {
            Self::Trigger => json!(defaults.trigger),
            Self::OpenDelay => json!(defaults.open_delay_ms),
            Self::Files => json!(defaults.opens_for_files),
            Self::Collapse => json!(defaults.collapse),
            Self::CloseDelay => json!(defaults.close_delay_ms),
            Self::Quiet => json!(defaults.scenes.quiet_in_fullscreen),
        }
    }

    fn decode(self, raw: &Value) -> Result<FormValue, BehaviorError> {
        match (self, raw) {
            (Self::Trigger, Value::String(name)) if Trigger::deserialize(raw).is_ok() => {
                Ok(FormValue::Text(name.clone().into()))
            }
            (Self::Collapse, Value::String(name)) if CollapseMode::deserialize(raw).is_ok() => {
                Ok(FormValue::Text(name.clone().into()))
            }
            (Self::Files | Self::Quiet, Value::Bool(on)) => Ok(FormValue::Flag(*on)),
            (Self::OpenDelay | Self::CloseDelay, Value::Number(number)) => {
                let ms = number.as_f64().ok_or(InvalidInput)?;
                let max = if self == Self::OpenDelay { MAX_OPEN_DELAY_MS } else { MAX_CLOSE_DELAY_MS };
                if !(0.0..=max).contains(&ms) {
                    return Err(OutOfRange);
                }
                Ok(FormValue::Number(ms))
            }
            _ => Err(InvalidInput),
        }
    }

    pub(super) fn value(self, raw: Option<&Value>) -> Result<FormValue, BehaviorError> {
        match raw {
            Some(value) => self.decode(value),
            None => self.decode(&self.usual()),
        }.map_err(|_| InvalidData)
    }

    pub(super) fn proposal(self, value: Option<&FormValue>) -> Result<Option<Value>, BehaviorError> {
        let raw = match value {
            None => return Ok(None),
            Some(FormValue::Text(text)) => json!(text.as_ref()),
            Some(FormValue::Flag(on)) => Value::Bool(*on),
            Some(FormValue::Number(ms)) if ms.is_finite() => json!(ms),
            Some(FormValue::Number(_)) => return Err(NonFinite),
            Some(FormValue::Many(_)) => return Err(InvalidInput),
        };
        self.decode(&raw)?;
        Ok((raw != self.usual()).then_some(raw))
    }
}

pub(super) fn fields(raw: Option<&Value>) -> Result<Option<&Fields>, BehaviorError> {
    raw.map(|value| value.as_object().ok_or(InvalidData)).transpose()
}

#[derive(Clone, Debug)]
pub struct BehaviorSnapshot {
    island: Option<Fields>,
}

impl BehaviorSnapshot {
    pub(super) fn new(raw: Option<Value>) -> Result<Self, BehaviorError> {
        let Some(raw) = raw else { return Ok(Self { island: None }) };
        let Value::Object(mut island) = raw else { return Err(InvalidData) };
        island.retain(|name, _| ROWS.iter().any(|row| {
            let (parent, leaf) = row.location();
            parent.unwrap_or(leaf) == name
        }));
        if let (Some(parent), leaf) = Row::Quiet.location()
            && let Some(group) = island.get_mut(parent).and_then(Value::as_object_mut)
        {
            group.retain(|name, _| name == leaf);
        }
        Ok(Self { island: Some(island) })
    }

    pub(super) fn raw(&self, row: Row) -> Result<Option<&Value>, BehaviorError> {
        row.raw(self.island.as_ref())
    }

    pub(super) fn matches_write(&self, row: Row, expected: Option<&Value>) -> Result<bool, BehaviorError> {
        row.matches_write(self.island.as_ref(), expected)
    }

    pub fn keys() -> impl Iterator<Item = SharedString> {
        ROWS.into_iter().map(|row| key(row.path()))
    }

    pub fn value(&self, key: &str) -> Result<FormValue, BehaviorError> {
        let row = Row::parse(key)?;
        row.value(self.raw(row)?)
    }

    pub fn default_value(key: &str) -> Result<FormValue, BehaviorError> {
        Row::parse(key)?.value(None)
    }

    pub fn changed(&self, key: &str) -> Result<bool, BehaviorError> {
        Ok(self.value(key)? != Self::default_value(key)?)
    }

    pub fn is_explicit(&self, key: &str) -> Result<bool, BehaviorError> {
        let row = Row::parse(key)?;
        let raw = self.raw(row)?;
        row.value(raw)?;
        Ok(raw.is_some())
    }

    pub fn visible(&self, key: &str) -> Result<bool, BehaviorError> {
        let row = Row::parse(key)?;
        row.visible(match row.condition() {
            Some(parent) => self.raw(parent)?,
            None => None,
        })
    }
}
