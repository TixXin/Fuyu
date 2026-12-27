mod catalog;
mod fields;
mod patch;

use app_kernel::Preferences;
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

fn needs_sources(edit: &NoticeEdit) -> bool {
    !edit.sources.is_empty() || !edit.switches.is_empty() || edit.order.as_ref().is_some_and(|ids| !ids.is_empty())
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
        if needs_sources(edit) {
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
    kept.edit(|parts| Ok(Fields::read(parts))).map_err(|_| Unavailable)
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

fn check(
    desk: &Desk,
    original: Option<&NoticeSnapshot>,
    edit: &NoticeEdit,
) -> Result<Option<Catalog>, NoticeSaveError> {
    if !needs_sources(edit) {
        return Ok(None);
    }
    let Some(kernel) = desk.plugin_kernel() else {
        return if original.is_some() { Err(Unavailable) } else { Ok(None) };
    };
    let before = original.map(|snapshot| snapshot.catalog.as_ref().ok_or(Unavailable)).transpose()?;
    let current = Catalog::read(&kernel);
    current.check(before, edit)?;
    Ok(Some(current))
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
    let checked = check(desk, original, edit)?;
    let (result, before) = desk.kept.edit(|parts| Ok(merge(parts, fields, edit))).map_err(|_| WriteFailed)??;
    if result == NoticeSave::Saved {
        let latest = read(&desk.kept)?;
        Patch::verify(&before, &latest, edit)?;
        if let Some(checked) = checked {
            let kernel = desk.plugin_kernel().ok_or(Unavailable)?;
            Catalog::read(&kernel).check(Some(&checked), edit)?;
        }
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
