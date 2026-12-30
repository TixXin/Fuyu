#[cfg(test)]
mod tests;

use app_kernel::Preferences;
use app_shell_core::open::apps::{self, APPS_MAX};

use super::super::{
    Conflict, Input, Invalid, IslandError, IslandSnapshot, PREFIX, Source, Unavailable, Value,
    WriteFailed, read_island, write_island,
};
use super::{List, Order, Row, checked, matches_order, stored};
use crate::{Facts, island};

pub struct AppListEdit(List);

#[must_use]
pub struct AppListReceipt {
    pub result: AppListSave,
    pub latest: Result<IslandSnapshot, IslandError>,
}

pub enum AppListSave {
    Saved(AppListUndo),
    Undone,
    Unchanged,
    Rejected(IslandError),
    WriteFailed,
    ChangedAfterWrite,
    Unverified(IslandError),
}

pub struct AppListUndo {
    kept: Preferences,
    reverse: List,
    created: Created,
}

#[derive(Clone, Copy, Default)]
struct Created {
    island: bool,
    scenes: bool,
}

fn original(snapshot: &IslandSnapshot) -> Result<&Value, IslandError> {
    if snapshot.trouble.is_some() {
        return Err(Unavailable);
    }
    snapshot.raw.as_ref().map_err(Clone::clone)
}

fn verify(snapshot: &IslandSnapshot, name: &str, expected: &Order) -> Result<(), IslandError> {
    let rows = checked(original(snapshot)?, name, Some(&snapshot.shown))?;
    matches_order(expected, rows)
}

fn path(key: &str) -> Result<&str, IslandError> {
    match key.strip_prefix(PREFIX) {
        Some(path @ ("scenes.apps" | "scenes.never_fullscreen")) => Ok(path),
        _ => Err(Invalid),
    }
}

fn added_as(row: &Row, written: &str) -> bool {
    matches!(row, Row::Whole(item) if item["process"] == apps::process_name(written))
}

impl AppListEdit {
    pub fn change(snapshot: &IslandSnapshot, key: &str, value: &Input) -> Result<Self, IslandError> {
        let path = path(key)?;
        let raw = original(snapshot)?;
        let Input::Many(items) = value else { return Err(Invalid) };
        if items.len() > APPS_MAX {
            return Err(Invalid);
        }
        let mut proposed = snapshot.shown.clone();
        if !island::store(&mut proposed, &Facts::default(), key, value) {
            return Err(Invalid);
        }
        let list = List::new(raw, &snapshot.shown, &proposed, path, value)?;
        let changed = |row: &Row| matches!(row, Row::Whole(_));
        if list.before.iter().flatten().any(changed) && list.after.iter().flatten().any(changed) {
            return Err(Conflict);
        }
        for (row, input) in list.after.iter().flatten().zip(items) {
            if changed(row) && !added_as(row, input) {
                return Err(Invalid);
            }
        }
        Ok(Self(list))
    }

    pub fn add(
        snapshot: &IslandSnapshot,
        key: &str,
        process: &str,
        name: &str,
    ) -> Result<Self, IslandError> {
        let path = path(key)?;
        let raw = original(snapshot)?;
        let mut proposed = snapshot.shown.clone();
        let scenes = &mut proposed.scenes;
        let count = if path == "scenes.apps" {
            let count = scenes.apps.len();
            scenes.apps = apps::add(&scenes.apps, process, name);
            count
        } else {
            let count = scenes.never_fullscreen.len();
            scenes.never_fullscreen = apps::add(&scenes.never_fullscreen, process, name);
            count
        };
        let list = List::proposed(raw, &snapshot.shown, &proposed, path, count + 1)?;
        if !list.after.as_ref().and_then(|rows| rows.last()).is_some_and(|row| added_as(row, process)) {
            return Err(Invalid);
        }
        Ok(Self(list))
    }

    pub fn save(self, source: &dyn Source) -> AppListReceipt {
        let Some(desk) = source.review_desk() else {
            return AppListReceipt {
                result: AppListSave::Rejected(Unavailable),
                latest: Err(Unavailable),
            };
        };
        self.0.run(&desk.kept, None)
    }
}

impl AppListUndo {
    pub fn check(&self, latest: &IslandSnapshot) -> Result<(), IslandError> {
        verify(latest, self.reverse.name, &self.reverse.before)
    }

    pub fn undo(self) -> AppListReceipt {
        self.reverse.run(&self.kept, Some(self.created))
    }
}

impl List {
    fn run(self, kept: &Preferences, undo: Option<Created>) -> AppListReceipt {
        let remove = undo.unwrap_or_default();
        let apply = |raw: &mut Value| {
            self.apply(raw)?;
            if remove.scenes && raw.get("scenes").and_then(Value::as_object).is_some_and(|v| v.is_empty()) {
                raw.as_object_mut().ok_or(Invalid)?.remove("scenes");
            }
            Ok(())
        };
        let written = write_island(kept, None, remove.island, apply, |before, next, island| {
            if undo.is_some() {
                return Ok(None);
            }
            let reverse = Self::between(self.name, stored(next, self.name)?, stored(before, self.name)?)?;
            let created = Created { island, scenes: before.get("scenes").is_none() };
            Ok(Some(AppListUndo { kept: kept.clone(), reverse, created }))
        });
        let latest = match &written {
            Err(WriteFailed) => Err(WriteFailed),
            Ok(Some(_)) => kept.edit(|_| Ok(())).map_err(|_| Unavailable).map(|()| read_island(kept)),
            _ => Ok(read_island(kept)),
        };
        let result = match written {
            Err(WriteFailed) => AppListSave::WriteFailed,
            Err(error) => AppListSave::Rejected(error),
            Ok(None) => AppListSave::Unchanged,
            Ok(Some(saved)) => {
                let verified = latest.as_ref().map_err(Clone::clone).and_then(|snapshot| match &saved {
                    Some(proof) => proof.check(snapshot),
                    None => verify(snapshot, self.name, &self.after),
                });
                match verified {
                    Err(Conflict) => AppListSave::ChangedAfterWrite,
                    Err(error) => AppListSave::Unverified(error),
                    Ok(()) => saved.map_or(AppListSave::Undone, AppListSave::Saved),
                }
            }
        };
        AppListReceipt { result, latest }
    }
}
