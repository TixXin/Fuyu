mod plan;
mod raw;
#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_shell_core::settings::{FadePreset, Material, Preset};
use serde_json::Value;

use super::{Fields, FormValue, LOOK, LookError, LookSnapshot, read};
use crate::{Source, desk::theme_edit::Dress};
use raw::{Created, Scope, State};

pub enum SideAction<'a> {
    Colors(&'static Preset),
    Material(Material),
    Fade(FadePreset),
    Set(&'a str, &'a FormValue),
    Follow(&'a str),
}

impl From<Dress> for SideAction<'_> {
    fn from(dress: Dress) -> Self {
        match dress {
            Dress::Colors(colors) => Self::Colors(colors),
            Dress::Material(material) => Self::Material(material),
            Dress::Fade(fade) => Self::Fade(fade),
        }
    }
}

pub struct SidePlan {
    scope: Scope,
    before: State,
    target: Fields,
    bar: Option<bool>,
}

struct Applied {
    previous: Fields,
    bar: Option<bool>,
    after: State,
    created: Created,
}

#[must_use]
pub struct SideReceipt {
    pub result: SideSave,
    pub latest: Result<LookSnapshot, LookError>,
}

pub enum SideSave {
    Saved(SideUndo),
    Unchanged,
    Undone,
    Rejected(LookError),
    WriteFailed,
    ChangedAfterWrite,
    Unverified(LookError),
}

pub struct SideUndo {
    kept: Preferences,
    reverse: Box<SidePlan>,
    created: Created,
}

impl SidePlan {
    pub fn save(self, source: &dyn Source) -> SideReceipt {
        let Some(desk) = source.review_desk() else {
            return SideReceipt {
                result: SideSave::Rejected(LookError::Unavailable),
                latest: Err(LookError::Unavailable),
            };
        };
        self.run(&desk.kept, None)
    }

    fn write(&self, kept: &Preferences, undo: Option<Created>) -> Result<Option<Applied>, LookError> {
        kept.edit(|parts| {
            let empty = Fields::new();
            let raw = match parts.get(LOOK) {
                Some(Value::Object(raw)) => raw,
                Some(_) => return Ok(Err(LookError::InvalidData)),
                None => &empty,
            };
            let current = match self.scope.capture(raw) {
                Ok(state) => state,
                Err(error) => return Ok(Err(error)),
            };
            if !self.scope.matches(&self.before, &current, undo.is_none()) {
                return Ok(Err(LookError::Conflict));
            }
            let previous = self.scope.selected(&current);
            if previous == self.target && current.bar == self.bar {
                return Ok(Ok(None));
            }
            let created = Created { look: !parts.contains_key(LOOK), table: current.own.is_none() };
            self.scope.replace(parts, &self.target, self.bar, undo)?;
            let raw = parts.get(LOOK).and_then(Value::as_object).unwrap_or(&empty);
            let after = self.scope.capture(raw).map_err(|error| format!("{error:?}"))?;
            Ok(Ok(Some(Applied { previous, bar: current.bar, after, created })))
        }).map_err(|_| LookError::WriteFailed)?
    }

    fn run(self, kept: &Preferences, undo: Option<Created>) -> SideReceipt {
        let written = self.write(kept, undo);
        let latest = if matches!(written, Ok(Some(_))) {
            kept.edit(|_| Ok(())).map_err(|_| LookError::Unavailable).and_then(|()| read(kept))
        } else {
            read(kept)
        };
        let result = match written {
            Err(LookError::WriteFailed) => SideSave::WriteFailed,
            Err(error) => SideSave::Rejected(error),
            Ok(None) => match self.verify(&self.before, &latest, true) {
                Ok(true) => SideSave::Unchanged,
                Ok(false) => SideSave::Rejected(LookError::Conflict),
                Err(error) => SideSave::Rejected(error),
            },
            Ok(Some(Applied { previous, bar, after, created })) => match self.verify(&after, &latest, false) {
                Err(error) => SideSave::Unverified(error),
                Ok(false) => SideSave::ChangedAfterWrite,
                Ok(true) if undo.is_some() => SideSave::Undone,
                Ok(true) => SideSave::Saved(SideUndo {
                    kept: kept.clone(),
                    reverse: Box::new(Self { scope: self.scope, before: after, target: previous, bar }),
                    created,
                }),
            },
        };
        SideReceipt { result, latest }
    }

    fn verify(
        &self,
        expected: &State,
        latest: &Result<LookSnapshot, LookError>,
        preparing: bool,
    ) -> Result<bool, LookError> {
        let raw = latest.as_ref().map_err(|error| *error)?.original()?;
        Ok(self.scope.matches(expected, &self.scope.capture(raw)?, preparing))
    }
}

impl SideUndo {
    pub fn is_current(&self, latest: &LookSnapshot) -> bool {
        let plan = &self.reverse;
        latest.original().and_then(|raw| plan.scope.capture(raw))
            .is_ok_and(|now| plan.scope.matches(&plan.before, &now, false))
    }

    pub fn undo(self) -> SideReceipt {
        self.reverse.run(&self.kept, Some(self.created))
    }
}
