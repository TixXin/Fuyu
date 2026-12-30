use std::{collections::BTreeMap, rc::Rc};

use app_shell_core::bar::items::Placement;
use fuyu_api::PluginRuntime;
use gpui::{App, SharedString, Window};

use super::{FreshSettings, Panel, Panels, Word};
use crate::fresh::{
    general::Setting, pages,
    panels::{docks, general_restore, gestures, look_restore},
    plugin_edit::sidebar::Row,
};

pub(super) struct Rows {
    pub(super) revision: usize,
    pub(super) ids: Vec<SharedString>,
    included: BTreeMap<SharedString, bool>,
}

impl Rows {
    pub(super) fn read(panels: &Panels) -> Self {
        let mut ids = Vec::new();
        let mut included = BTreeMap::new();
        for row in panels.changes.iter().flat_map(|group| &group.items) {
            let id = &row.id;
            let allowed = !gestures::in_sidebar(id) && !docks::in_sidebar(id)
                && panels.list.blocked(id).is_none() && panels.index.can_restore(id);
            if included.insert(id.clone(), allowed).is_none() && allowed {
                ids.push(id.clone());
            }
        }
        Self { revision: panels.list.bind().0, ids, included }
    }

    pub(super) fn includes(&self, id: &SharedString) -> bool {
        self.included.get(id) == Some(&true)
    }

    pub(super) fn has_skipped(&self) -> bool {
        self.included.len() > self.ids.len()
    }

    pub(super) fn selected(&self, panels: &Panels, picked: &SharedString) -> Option<(SharedString, String)> {
        if !self.includes(picked) {
            return None;
        }
        let row = panels.changes.iter().flat_map(|group| &group.items).find(|row| row.id == *picked)?;
        let title = row.label.lines().next()?;
        let prefix = pages::plugin_of(pages::page_of(picked)).map_or(String::new(), |owner| {
            let key = pages::field_of(picked).and_then(crate::spec::parts).map_or("", |(_, key)| key);
            format!("{owner} › {key} · ")
        });
        Some((picked.clone(), format!("{} · {prefix}{title}", Word::SidebarSelected.text(panels.lang))))
    }
}

pub(super) struct Scope {
    pub(super) rows: Rc<Rows>,
    pub(super) side: (bool, bool),
    request: u64,
    changes: u64,
    bar: Option<Vec<Placement>>,
    plugins: Vec<(Row, Option<PluginRuntime>)>,
}

fn available(view: &FreshSettings, rows: &Rows, window: &Window, cx: &App) -> bool {
    let panels = &view.panels;
    view.window == window.window_handle() && view.sides.read(cx).is_open()
        && view.loaded && view.plugin_edit.has_read(view.reading.get())
        && panels.panel == Panel::Changed && panels.reindexing().is_none()
        && !panels.look.pending() && !panels.list.busy()
        && !rows.ids.is_empty() && rows.revision == panels.list.bind().0
}

impl Scope {
    pub(super) fn new(view: &FreshSettings, rows: &Rc<Rows>, window: &Window, cx: &App) -> Option<Self> {
        if !available(view, rows, window, cx) {
            return None;
        }
        let sides = view.sides.read(cx);
        let request = view.reading.get();
        let mut bar = None;
        let mut plugins = Vec::new();
        for id in &rows.ids {
            if let Some(owner) = pages::plugin_of(pages::page_of(id)) {
                let row = Row::capture(&view.known, &view.panels.index, id, request).ok()?;
                plugins.push((row, view.known.facts.card(owner).map(|card| card.runtime)));
            }
            if view.panels.index.is_bar_group(id) {
                bar = Some(view.known.island.bar_items.clone());
            }
        }
        Some(Self {
            request, changes: view.changes, rows: rows.clone(), bar, plugins,
            side: (sides.is_on_right(), sides.is_drawer_open()),
        })
    }

    pub(super) fn matches(&self, view: &FreshSettings, rows: &Rows, window: &Window, cx: &App) -> bool {
        let sides = view.sides.read(cx);
        available(view, rows, window, cx)
            && self.request == view.reading.get() && self.changes == view.changes
            && self.side == (sides.is_on_right(), sides.is_drawer_open())
            && self.rows.revision == rows.revision && self.rows.included == rows.included
            && self.bar.as_ref().is_none_or(|bar| *bar == view.known.island.bar_items)
            && self.plugins.iter().all(|(row, runtime)| {
                view.known.facts.card(row.plugin()).map(|card| card.runtime) == *runtime
            })
    }

    pub(super) fn ready(&self, view: &FreshSettings) -> bool {
        if self.plugins.iter().any(|(row, _)| view.check_sidebar(row, None, false).is_err()) {
            return false;
        }
        let index = &view.panels.index;
        for id in &self.rows.ids {
            if let Some(to) = general_restore::target(id) {
                let values = index.usual(id);
                let [(key, [_, before])] = values.as_slice() else { return false };
                let Some(from) = Setting::from_field(key, before) else { return false };
                if key != to.key() || view.general.saving(key) || to.current(&view.known) != Some(from) {
                    return false;
                }
            }
            if look_restore::field(id) {
                let Some(key) = pages::field_of(id) else { return false };
                let Some(raw) = index.look_row(id) else { return false };
                let Some(now) = view.known.look.snapshot() else { return false };
                if view.appearance.sidebar_busy(key) || view.theme_pending().is_some()
                    || raw.same_raw(key, now) != Ok(true)
                    || crate::LookSnapshot::prerequisite(key).is_some_and(|(parent, _)| raw.same_raw(parent, now) != Ok(true))
                {
                    return false;
                }
            }
        }
        true
    }
}
