use app_kernel::SwitchSnapshot;
use app_shell_core::pages::layout::{Dock, PageLayout, Sides};
use serde::Deserialize;
use serde_json::json;

use super::{Conflict, Desk, Invalid, IslandEdit, IslandError, IslandSnapshot, Operation, Unavailable, Value, fields};

pub(super) struct Seat {
    dock: fields::Patch,
    page: String,
    owner: Option<SwitchSnapshot>,
    was_hidden: bool,
    hide_at: Option<usize>,
    keep_one: Vec<String>,
    sides: Sides,
}

fn layout(raw: &Value) -> Result<PageLayout, IslandError> {
    let saved = fields::at(raw, &["layout"])?;
    let layout = saved.map(PageLayout::deserialize).transpose().map_err(|_| Invalid)?.unwrap_or_default();
    if layout.docks.iter().any(|(key, dock)| key.is_empty() || *dock == Dock::Top)
        || layout.hidden.iter().any(String::is_empty)
    {
        return Err(Invalid);
    }
    Ok(layout)
}

fn hidden(layout: &PageLayout, page: &str) -> Result<Option<usize>, IslandError> {
    let mut entries = layout.hidden.iter().enumerate().filter(|(_, id)| *id == page);
    let index = entries.next().map(|(index, _)| index);
    if entries.next().is_some() { Err(Invalid) } else { Ok(index) }
}

impl IslandSnapshot {
    pub(crate) fn hidden_at(&self, page: &str) -> Result<Option<usize>, IslandError> {
        if self.trouble.is_some() {
            return Err(Unavailable);
        }
        let raw = self.raw.as_ref().map_err(Clone::clone)?;
        let mut index = None;
        if let Some(list) = fields::at(raw, &["layout", "hidden"])? {
            for (at, value) in list.as_array().ok_or(Invalid)?.iter().enumerate() {
                let id = value.as_str().filter(|id| !id.is_empty()).ok_or(Invalid)?;
                if id == page && index.replace(at).is_some() {
                    return Err(Invalid);
                }
            }
        }
        if index.is_some() != self.shown.layout.is_hidden(page) {
            return Err(Invalid);
        }
        Ok(index)
    }
}

impl IslandEdit {
    pub(crate) fn with_seat(
        self, page: &str, owner: Option<SwitchSnapshot>, was_hidden: bool,
        hide_at: Option<usize>, keep_one: Vec<String>,
    ) -> Result<Self, IslandError> {
        let Operation::Fields(dock) = self.op else { return Err(Invalid) };
        let [left, right] = self.wings.ok_or(Invalid)?;
        let seat = Seat {
            dock, page: page.to_owned(), owner, was_hidden, hide_at, keep_one,
            sides: Sides { left, right },
        };
        Ok(Self { op: Operation::Seat(Box::new(seat)), wings: self.wings })
    }
}

impl Seat {
    pub(super) fn guarded<T>(&self, desk: &Desk, write: impl FnOnce() -> Result<T, IslandError>) -> Result<T, IslandError> {
        let Some(original) = &self.owner else {
            return if self.page == "fuyu#home" { write() } else { Err(Unavailable) };
        };
        if !self.page.split_once('#').is_some_and(|(id, key)| id == original.id() && !key.is_empty()) {
            return Err(Invalid);
        }
        let kernel = desk.plugin_kernel().ok_or(Unavailable)?;
        kernel.try_with_installed_providers([original.id()].into(), || {
            let installed = kernel.plugins_with_switches().into_iter().any(|(_, now)| {
                original.same_installation(&now) && now.saved_on() && !now.paused() && !now.hunted()
                    && !now.runtime_blocked() && !now.update_pending()
            });
            if !installed { return Err(Conflict); }
            write()
        }).map_err(|_| Conflict)?
    }

    pub(super) fn apply(&self, raw: &mut Value) -> Result<(), IslandError> {
        let before = layout(raw)?;
        let index = hidden(&before, &self.page)?;
        if index.is_some() != self.was_hidden {
            return Err(Conflict);
        }
        if !self.keep_one.is_empty() {
            let shown = before.cleaned();
            if !self.keep_one.iter().any(|id| !shown.is_hidden(id) && shown.dock(id, self.sides) == Dock::Top) {
                return Err(Conflict);
            }
        }
        self.dock.apply(raw)?;
        if self.was_hidden != self.hide_at.is_some() {
            let list = raw.as_object_mut().ok_or(Invalid)?.entry("layout").or_insert_with(|| json!({}))
                .as_object_mut().ok_or(Invalid)?.entry("hidden").or_insert_with(|| json!([]))
                .as_array_mut().ok_or(Invalid)?;
            if let Some(index) = index {
                list.remove(index);
            } else if let Some(at) = self.hide_at {
                list.insert(at.min(list.len()), Value::String(self.page.clone()));
            }
        }
        Ok(())
    }

    pub(super) fn current(&self, raw: &Value) -> bool {
        self.dock.current(raw) && layout(raw).and_then(|layout| hidden(&layout, &self.page))
            .is_ok_and(|index| index.is_some() == self.hide_at.is_some())
    }
}
