use std::{collections::HashSet, rc::Rc};

use app_kit::{context_menu::MenuGroup, list::Row};
use fuyu_view as view;
use gpui::{IntoElement, SharedString, div};

use super::{Held, ListKept, Page, collect_ids, walk_row};

#[cfg(test)]
mod tests;

pub(super) fn tag_menu(groups: &mut [MenuGroup], prefix: &str) {
    for item in groups.iter_mut().flat_map(|group| &mut group.items) {
        if !item.danger || !item.id.trim().is_empty() {
            item.id = format!("{prefix}{}", item.id).into();
        }
        tag_menu(&mut item.inside, prefix);
    }
}

pub(super) fn while_cached(mut row: Row, held: &Rc<Held>) -> Row {
    for draw in row.lead.iter_mut().chain(&mut row.meta).chain(&mut row.extra)
        .chain(&mut row.trail).chain(&mut row.below).chain(&mut row.buttons).chain(&mut row.inside)
    {
        let cached = Rc::downgrade(held);
        let original = Rc::clone(draw);
        *draw = Rc::new(move |window, cx| {
            if cached.upgrade().is_some() { original(window, cx) } else { div().into_any_element() }
        });
    }
    row
}

impl ListKept {
    pub(super) fn remove_at(&mut self, place: usize) -> Option<Rc<Held>> {
        let old = self.rows.remove(&place)?;
        let id = old.row.id.as_str();
        if self.positions.get(id) == Some(&place) {
            self.positions.remove(id);
            self.menus.borrow_mut().remove(id);
            self.files.borrow_mut().remove(id);
        }
        Some(old)
    }
}

impl Page {
    pub(super) fn displaced_rows(&self, list: &SharedString, from: usize, rows: &[view::Row]) -> Option<HashSet<(SharedString, usize)>> {
        let kept = self.kept.lists.get(list.as_ref())?;
        let end = from.checked_add(rows.len())?;
        if !rows.is_empty() && end > kept.spec.total {
            return None;
        }
        let replaced = from..end;
        let mut displaced = HashSet::new();
        let mut claim = |name: &SharedString, source: &ListKept, place: usize| {
            if name == list && replaced.contains(&place) {
                return Some(());
            }
            if source.fresh.contains(&place) {
                return None;
            }
            displaced.insert((name.clone(), place));
            Some(())
        };
        let mut seen = HashSet::new();
        let mut keys = Vec::new();
        for row in rows {
            if !seen.insert(&row.id) {
                return None;
            }
            if let Some(&place) = kept.positions.get(row.id.as_str()) {
                claim(list, kept, place)?;
            }
            row.check_title(kept.spec.picks).ok()?;
            walk_row(row, &mut |found| collect_ids(found, &mut keys));
        }
        let typing = self.shared.typing.borrow();
        let mut unique = HashSet::new();
        for key in keys {
            if !unique.insert(key) || self.kept.page_ids.contains(key) {
                return None;
            }
            let Some(owner) = typing.get(key) else { continue };
            let (name, id) = owner.row.as_ref()?;
            let source = self.kept.lists.get(name.as_ref())?;
            claim(name, source, *source.positions.get(id)?)?;
        }
        Some(displaced)
    }
}
