use std::{borrow::Cow, cell::LazyCell, collections::BTreeMap};

use app_kit::form::RecordEdit;
use fuyu_api::{conditions_hold, is_wanted};

use super::{Edits, Entry, Issue, Json, Patch, Setting, Values, ordinary, spec};

fn on_system(fields: &[Setting]) -> Cow<'_, [Setting]> {
    let mut visible = Cow::Borrowed(fields);
    for (i, field) in fields.iter().enumerate() {
        if !field.systems.is_empty() && !spec::shown(field) {
            visible.to_mut()[i].extra.insert("hidden".into(), Json::Bool(true));
        }
    }
    visible
}

fn editable(fields: &[Setting], visible: &[Setting], field: &Setting, now: &dyn Fn(&Setting) -> Json) -> bool {
    ordinary(field) && spec::shown(field) && field.condition_problems(fields).is_empty()
        && is_wanted(visible, &field.key, now)
        && field.disabled_if().is_ok_and(|tests| tests.is_empty() || !conditions_hold(fields, &tests, now))
}

fn find<'a>(table: &'a Json, key: &str, id: &str) -> Option<&'a Json> {
    table.as_array()?.iter().find(|row| row.get(key).and_then(Json::as_str) == Some(id))
}

fn allowed(
    fields: &[Setting], field: &Setting, before: &Json, proposal: Option<&Json>,
    now: &dyn Fn(&Setting) -> Json,
) -> bool {
    if !editable(fields, &on_system(fields), field, now) { return false; }
    let Some(value) = proposal else { return true };
    let (Ok(d), Some(rows)) = (field.details(), value.as_array()) else { return false };
    let old: BTreeMap<_, _> = before.as_array().into_iter().flatten().filter_map(|row| {
        Some((row.get(&d.id_key)?.as_str()?, row))
    }).collect();
    let columns = on_system(&d.item_fields);
    let seed = LazyCell::new(|| spec::table::edited(field, &Json::Null, &RecordEdit::Add));
    for row in rows {
        let Some(id) = row.get(&d.id_key).and_then(Json::as_str) else { return false };
        let Some(original) = old.get(id).copied().or_else(|| seed.as_ref()?.get(0)) else { return false };
        let current = |col: &Setting| row.get(&col.key).unwrap_or(&col.default).clone();
        for col in columns.iter().filter(|col| col.key != d.id_key) {
            let was = original.get(&col.key).unwrap_or(&col.default);
            let next = row.get(&col.key).unwrap_or(&col.default);
            if !spec::same(was, next) && !editable(&d.item_fields, &columns, col, &current) {
                return false;
            }
        }
    }
    true
}

pub(super) fn stage(entry: &Entry, field: &Setting, edit: &RecordEdit, tables: &mut Edits) -> Result<(), Issue> {
    if !spec::table::is_table(field) { return Err(Issue::Invalid); }
    if matches!(edit, RecordEdit::Reset) {
        tables.insert(field.key.clone(), None);
        return Ok(());
    }
    let value = spec::edit_records(entry, field, edit).ok_or(Issue::Invalid)?;
    if entry.draft(field) == &value { return Ok(()); }
    let RecordEdit::Cell { id, column, .. } = edit else {
        tables.insert(field.key.clone(), Some(value));
        return Ok(());
    };
    let d = field.details().map_err(|_| Issue::Invalid)?;
    let col = d.item_fields.iter().find(|col| col.key == column.as_ref()).ok_or(Issue::Invalid)?;
    let previous = find(entry.draft(field), &d.id_key, id).ok_or(Issue::Invalid)?;
    let next = find(&value, &d.id_key, id).and_then(|row| row.get(&col.key)).ok_or(Issue::Invalid)?;
    if spec::same(previous.get(&col.key).unwrap_or(&col.default), next) { return Ok(()); }
    let cell = match find(entry.now(field), &d.id_key, id) {
        Some(row) if spec::same(row.get(&col.key).unwrap_or(&col.default), next) => row.get(&col.key),
        _ => Some(next),
    }.cloned();
    let table = tables.entry(field.key.clone()).or_insert(Some(value));
    let row = table.as_mut().and_then(Json::as_array_mut).and_then(|rows| rows.iter_mut()
        .find(|row| row.get(&d.id_key).and_then(Json::as_str) == Some(id.as_ref())))
        .and_then(Json::as_object_mut).ok_or(Issue::Invalid)?;
    match cell {
        Some(value) => { row.insert(col.key.clone(), value); }
        None => { row.remove(&col.key); }
    }
    Ok(())
}

pub(super) fn finish(entry: &mut Entry, tables: Edits, edits: &mut Edits) -> Result<(), Issue> {
    if tables.is_empty() { return Ok(()); }
    let mut blocked = false;
    for (name, edit) in &tables {
        let field = entry.settings.iter().find(|s| s.key == *name).ok_or(Issue::Invalid)?;
        if edit.as_ref() == Some(entry.now(field)) { continue; }
        let now = |s: &Setting| match tables.get(&s.key) {
            Some(value) => value.as_ref().unwrap_or(&s.default).clone(),
            None => entry.now(s).clone(),
        };
        if !allowed(&entry.settings, field, entry.now(field), edit.as_ref(), &now) {
            blocked = true;
            break;
        }
    }
    for (name, edit) in tables {
        let field = entry.settings.iter().find(|s| s.key == name).ok_or(Issue::Invalid)?;
        if edit.as_ref() == Some(entry.now(field)) {
            entry.values.drafts.remove(&name);
        } else if let Some(value) = edit.as_ref() && (blocked || !field.accepts(value)) {
            entry.values.drafts.insert(name, value.clone());
        } else if !blocked {
            entry.values.drafts.remove(&name);
            entry.values.insert(name.clone(), edit.as_ref().unwrap_or(&field.default).clone());
            edits.insert(name, edit);
        }
    }
    if blocked { Err(Issue::Blocked) } else { Ok(()) }
}

impl Patch {
    pub(super) fn records_allowed(&self, prior: &Values) -> bool {
        let fields = &self.opened.manifest.settings;
        let now = |s: &Setting| {
            if self.clear.contains(&s.key) { return s.default.clone(); }
            self.values.get(&s.key).or_else(|| prior.get(&s.key)).unwrap_or(&s.default).clone()
        };
        fields.iter().filter(|s| spec::table::is_table(s)).all(|field| {
            let edit = self.values.get(&field.key);
            if edit.is_none() && !self.clear.contains(&field.key) { return true; }
            prior.get(&field.key).is_some_and(|before| allowed(fields, field, before, edit, &now))
        })
    }
}
