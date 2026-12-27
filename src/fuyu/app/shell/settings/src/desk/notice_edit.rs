mod catalog;
mod fields;
mod patch;

use std::collections::BTreeSet;

use app_kernel::{Preferences, SettingsError};
use app_shell_core::arbiter::notices::Notices;

use super::{Desk, ISLAND};
use crate::{
    NoticeEdit, NoticeSave, NoticeSaveError,
    NoticeSaveError::{Conflict, InvalidData, Unavailable, WriteFailed},
    Offer,
};
use catalog::Catalog;
pub use catalog::NoticeSourceState;
use fields::Fields;
use patch::Patch;

type SourceKey = (String, String);

fn targets(edit: &NoticeEdit) -> impl Iterator<Item = (&str, Option<&str>)> {
    let sources = edit.sources.keys().map(|(plugin, id)| (plugin.as_str(), Some(id.as_str())));
    let plugins = edit.switches.keys().chain(edit.order.iter().flatten());
    sources.chain(plugins.map(|plugin| (plugin.as_str(), None)))
}

#[derive(Clone)]
pub struct NoticeSnapshot {
    fields: Fields,
    catalog: Option<Catalog>,
}

impl NoticeSnapshot {
    pub fn notices(&self) -> (Notices, Option<String>) {
        self.fields.display()
    }

    pub fn sources(&self) -> Option<&[Offer]> {
        self.catalog.as_ref().map(|catalog| catalog.offers.as_slice())
    }

    pub fn source_state(&self, plugin: &str, id: &str) -> NoticeSourceState {
        Catalog::state(self.catalog.as_ref(), plugin, id)
    }

    pub fn check_sources(&self, latest: &Self, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        patch::validate(edit)?;
        if targets(edit).next().is_some() {
            let before = self.catalog.as_ref().ok_or(Unavailable)?;
            latest.catalog.as_ref().ok_or(Unavailable)?.check(Some(before), edit)?;
        }
        Ok(())
    }

    pub fn check_applied(&self, latest: &Self, edit: &NoticeEdit) -> Result<(), NoticeSaveError> {
        self.check_sources(latest, edit)?;
        Patch::verify(&self.fields, &latest.fields, edit)
    }
}

fn read(kept: &Preferences) -> Result<Fields, NoticeSaveError> {
    kept.edit(|parts| Ok(Fields::read(parts))).map_err(|_| InvalidData)
}

pub(super) fn notices(kept: &Preferences) -> (Notices, Option<String>) {
    match read(kept) {
        Ok(fields) => fields.display(),
        Err(_) => (Notices::default(), Some("notice settings unavailable".to_owned())),
    }
}

pub(super) fn snapshot(desk: &Desk) -> Option<NoticeSnapshot> {
    let catalog = desk.plugin_kernel().map(|kernel| Catalog::read(&kernel));
    let fields = read(&desk.kept).ok()?;
    Some(NoticeSnapshot { fields, catalog })
}

fn with_sources<T>(
    desk: &Desk,
    original: Option<&NoticeSnapshot>,
    edit: &NoticeEdit,
    write: impl FnOnce() -> Result<T, NoticeSaveError>,
) -> Result<T, NoticeSaveError> {
    let ids: BTreeSet<_> = targets(edit).map(|(plugin, _)| plugin).collect();
    if ids.is_empty() {
        return write();
    }
    let before = original.map(|snapshot| snapshot.catalog.as_ref().ok_or(Unavailable)).transpose()?;
    let Some(kernel) = desk.plugin_kernel() else {
        return if original.is_some() { Err(Unavailable) } else { write() };
    };
    kernel.try_with_installed_providers(ids, || {
        Catalog::read(&kernel).check(before, edit)?;
        write()
    }).map_err(|error| match error {
        SettingsError::NotInstalled | SettingsError::Conflict => Conflict,
        _ => Unavailable,
    })?
}

fn merge(
    parts: &mut serde_json::Map<String, serde_json::Value>,
    original: &Fields,
    edit: &NoticeEdit,
) -> Result<(NoticeSave, Fields), NoticeSaveError> {
    let now = Fields::read(parts);
    let result = Patch::plan(original, &now, edit)?.apply(parts);
    Ok((result, now))
}

fn save(
    desk: &Desk,
    fields: &Fields,
    original: Option<&NoticeSnapshot>,
    edit: &NoticeEdit,
) -> Result<NoticeSave, NoticeSaveError> {
    patch::validate(edit)?;
    let (result, before) = with_sources(desk, original, edit, || {
        desk.kept.edit(|parts| Ok(merge(parts, fields, edit))).map_err(|_| WriteFailed)?
    })?;
    if result == NoticeSave::Saved {
        let latest = read(&desk.kept)?;
        Patch::verify(&before, &latest, edit)?;
    }
    Ok(result)
}

pub(super) fn legacy(
    desk: &Desk,
    original: &Notices,
    edit: &NoticeEdit,
) -> Result<NoticeSave, NoticeSaveError> {
    save(desk, &Fields::legacy(original), None, edit)
}

pub(super) fn guarded(
    desk: &Desk,
    original: &NoticeSnapshot,
    edit: &NoticeEdit,
) -> Result<NoticeSave, NoticeSaveError> {
    save(desk, &original.fields, Some(original), edit)
}

#[cfg(test)]
mod tests;
