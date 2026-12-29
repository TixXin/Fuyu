use std::collections::{BTreeMap, BTreeSet};

use super::{Json, PluginSnapshot, Setting, Word, is_table, ordinary};
use crate::spec::table::declared;

#[derive(Clone)]
pub(super) struct Saved {
    pub before: Option<Json>,
    pub previous_version: Option<u64>,
    pub overridden: bool,
}

pub(super) fn allowed(field: &Setting) -> bool {
    let public = |s: &Setting| ordinary(s) && !s.extra.contains_key("private");
    is_table(field) && public(field) && field.details().is_ok_and(|d| {
        let mut names = BTreeSet::new();
        !d.id_key.is_empty() && d.item_fields.iter().all(|col| {
            public(col) && !col.key.is_empty() && names.insert(&col.key) && !col.extra.contains_key("item_fields")
        }) && d.item_fields.iter().any(|col| col.key == d.id_key && col.kind == fuyu_api::SettingKind::Text)
    })
}

fn valid(field: &Setting, raw: &Json, overridden: bool) -> bool {
    if !overridden && raw != &field.default {
        return false;
    }
    (!overridden && raw.is_null()) || field.accepts(raw)
}

type Cells<'a> = BTreeMap<&'a str, BTreeMap<&'a str, &'a Json>>;

fn old_cells<'a>(field: &Setting, raw: &'a Json) -> Option<Cells<'a>> {
    let details = field.details().ok()?;
    let declared: BTreeSet<_> = details.item_fields.iter().map(|col| &col.key).collect();
    let mut rows = BTreeMap::new();
    if raw.is_null() { return Some(rows); }
    for row in raw.as_array()? {
        let row = row.as_object()?;
        let id = row.get(&details.id_key)?.as_str()?;
        let cells = row.iter().filter(|(name, _)| !declared.contains(name))
            .map(|(name, value)| (name.as_str(), value)).collect();
        if id.trim().is_empty() || rows.insert(id, cells).is_some() {
            return None;
        }
    }
    Some(rows)
}

fn kept(field: &Setting, before: &Json, after: &Json) -> bool {
    let (Some(old), Some(now)) = (old_cells(field, before), old_cells(field, after)) else { return false };
    old.iter().all(|(id, cells)| now.get(id) == Some(cells))
        && now.iter().all(|(id, cells)| cells.is_empty() || old.contains_key(id))
}

impl Saved {
    pub(super) fn capture(
        field: &Setting, previous: &PluginSnapshot, saved: &PluginSnapshot, previous_version: Option<u64>,
    ) -> Result<Self, Word> {
        let key = &field.key;
        let before = previous.values().get(key).ok_or(Word::TableUndoChanged)?;
        let after = saved.values().get(key).ok_or(Word::TableUndoChanged)?;
        let was_set = previous.is_set(key);
        let overridden = saved.is_set(key);
        if !valid(field, before, was_set) || !valid(field, after, overridden)
            || before == after && was_set == overridden {
            return Err(Word::TableUndoChanged);
        }
        if !kept(field, before, after) {
            return Err(Word::TableUndoLost);
        }
        Ok(Self {
            before: was_set.then(|| declared(field, before.clone())),
            previous_version,
            overridden,
        })
    }

    pub(super) fn restored(&self, field: &Setting, expected: &PluginSnapshot, result: &PluginSnapshot) -> bool {
        let Some(after) = expected.values().get(&field.key) else { return false };
        let Some(raw) = result.values().get(&field.key) else { return false };
        expected.is_set(&field.key) == self.overridden && result.is_set(&field.key) == self.before.is_some()
            && kept(field, raw, after) && match &self.before {
                None => raw == &field.default,
                Some(before) => declared(field, raw.clone()) == *before,
            }
    }
}
