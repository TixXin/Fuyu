use app_kit::form::{Control, FormSpec, RecordEdit};
use gpui::{Context, SharedString, Window};

use super::{BTreeMap, BTreeSet, SettingsWindow, pages, spec};
use crate::window::plugin_patch::editable;

#[derive(Default)]
pub(in crate::window::plugin_patch) struct Tables {
    next_visit: u64,
    watching: bool,
    visible: bool,
    detail: bool,
    fields: BTreeMap<SharedString, Table>,
}

struct Table {
    action: SharedString,
    add: bool,
    remove: bool,
    sortable: bool,
    rows: BTreeMap<SharedString, BTreeSet<SharedString>>,
}

impl Table {
    fn allows(&self, edit: &RecordEdit) -> bool {
        match edit {
            RecordEdit::Add => self.add,
            RecordEdit::Remove(id) => self.remove && self.rows.contains_key(id),
            RecordEdit::Move(id, to) => self.sortable && id != to && self.rows.contains_key(id) && self.rows.contains_key(to),
            RecordEdit::Cell { id, column, .. } => self.rows.get(id).is_some_and(|cells| cells.contains(column)),
            RecordEdit::Reset => true,
        }
    }
}

impl Tables {
    pub(super) fn resuming(&self) -> bool {
        !self.visible && !self.fields.is_empty()
    }

    pub(in crate::window::plugin_patch) fn clear(&mut self) {
        self.fields.clear();
        self.visible = false;
    }

    pub(in crate::window::plugin_patch) fn retire(&mut self) -> Self {
        self.clear();
        std::mem::take(self)
    }
}

impl SettingsWindow {
    pub(in crate::window::plugin_patch) fn bind_tables(&mut self, made: &mut FormSpec, window: &mut Window, cx: &mut Context<Self>) {
        let visible = self.plugin_form_visible(window);
        let tables = &mut self.forms.tables;
        let previous = std::mem::take(&mut tables.fields);
        tables.visible = visible;
        tables.detail = self.detail;
        if !self.loaded || self.forms.owners.is_empty() || !matches!(self.page, pages::PLUGINS | pages::CHANGED) { return; }
        let next = self.plugin_views.changed.as_mut().map_or(&mut tables.next_visit, |form| &mut form.next_visit);
        let visit = *next;
        for field in made.sections.iter_mut().flat_map(|section| &mut section.fields) {
            let Control::Records { rows, min, max, sortable, .. } = &mut field.control else { continue };
            if !field.blocked.is_empty() { continue; }
            let key = field.key.clone();
            if let Some(old) = previous.get(&key) {
                field.key = old.action.clone();
            } else {
                *next = visit + 1;
                if visit != 0 {
                    field.key = format!("record {visit} {key}").into();
                }
            }
            if field.key != key {
                for cell in rows.iter_mut().flat_map(|row| &mut row.cells) {
                    cell.key = format!("{} {}", field.key, cell.key).into();
                }
            }
            tables.fields.insert(key, Table {
                action: field.key.clone(),
                add: rows.len() < *max,
                remove: rows.len() > *min,
                sortable: *sortable,
                rows: rows.iter().map(|row| {
                    let cells = row.cells.iter().filter(|cell| cell.blocked.is_empty())
                        .filter_map(|cell| cell.key.rsplit_once(' ').map(|(_, column)| column.to_owned().into()))
                        .collect();
                    (row.id.clone(), cells)
                }).collect(),
            });
        }
        if !tables.fields.is_empty() && !tables.watching {
            tables.watching = true;
            self._heard.push(cx.observe_in(&cx.entity(), window, |this, _, window, cx| this.table_visibility(window, cx)));
            self._heard.push(cx.observe_window_bounds(window, Self::table_visibility));
        }
        if visible && self.page == pages::PLUGINS && !tables.fields.is_empty() {
            self.point_table(window, cx);
        }
    }

    pub(in crate::window) fn mounted_table_key(&self, key: &SharedString) -> Option<&SharedString> {
        self.forms.tables.fields.get(key).map(|table| &table.action)
    }

    fn point_table(&self, window: &Window, cx: &mut Context<Self>) {
        let Some(plugin) = self.chosen.as_deref() else { return };
        let target = |key: &SharedString| {
            let action = self.mounted_table_key(key)?;
            (action != key).then(|| (key.clone(), action.clone()))
        };
        let landing = self.landing.as_ref().and_then(|(page, id, key)| {
            if *page != pages::PLUGINS || id.as_deref() != Some(plugin) { return None; }
            target(&spec::key(plugin, spec::parts(key).map_or(key.as_str(), |(_, name)| name)))
        });
        let results: BTreeMap<_, _> = self.hits.iter().enumerate().filter_map(|(index, hit)| {
            Some((index, target(hit.field.as_ref()?)?))
        }).collect();
        if landing.is_none() && results.is_empty() { return; }
        let form = self.form.entity_id();
        cx.defer_in(window, move |this, window, cx| {
            if this.page != pages::PLUGINS || !this.plugin_form_visible(window) || form != this.form.entity_id() { return; }
            let item = this.results.as_ref().and_then(|(_, at)| results.get(at)).or(landing.as_ref());
            if let Some((key, action)) = item && this.mounted_table_key(key) == Some(action) {
                this.form.update(cx, |form, cx| form.point(action.clone(), Some(this.scroll.clone()), cx));
            }
        });
    }

    fn table_visibility(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.forms.tables.fields.is_empty() { return; }
        let visible = self.plugin_form_visible(window);
        if self.forms.tables.visible == visible { return; }
        if visible {
            self.display_form(window, cx);
            cx.notify();
        } else {
            self.forms.tables.visible = false;
        }
    }

    pub(in crate::window::plugin_patch) fn table_installed(&self, key: &str) -> bool {
        let Some((plugin, _)) = spec::parts(key) else { return false };
        let Some(owner) = self.forms.owners.get(plugin) else { return false };
        owner.confirmed.matches_manifest(&owner.opened.manifest)
            && self.writes.kernel().is_some_and(|kernel| owner.opened.installed(&kernel))
    }

    pub(in crate::window::plugin_patch) fn table_key(&self, action: &SharedString, edit: &RecordEdit) -> Option<SharedString> {
        if !self.loaded || !self.query.is_empty() || !self.forms.tables.visible { return None; }
        let (key, table) = self.forms.tables.fields.iter().find(|(_, table)| table.action == *action)?;
        let (plugin, name) = spec::parts(key)?;
        let owner = self.forms.owners.get(plugin)?;
        let entry = self.plugin_entry(plugin)?;
        match self.page {
            pages::PLUGINS if self.chosen.as_deref() == Some(plugin) && !self.named.is_empty()
                && self.detail == self.forms.tables.detail => {}
            pages::CHANGED if owner.overridden(name) || entry.values.drafts.contains_key(name) => {}
            _ => return None,
        }
        if !table.allows(edit) || entry.values.version != owner.opened.manifest.version
            || !owner.confirmed.values().contains_key(name) || matches!(owner.tail.get(), Some(Err(_)))
            || !editable(&owner.projected(entry), name).is_some_and(spec::table::is_table)
        {
            return None;
        }
        Some(key.clone())
    }
}
