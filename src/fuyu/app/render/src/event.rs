use std::{collections::{HashMap, HashSet, hash_map::Entry}, sync::Arc};

use app_kit::slider::SlideEvent;
use fuyu_api::UserAct;
use gpui::SharedString;

use crate::walk::{Cell, Found};

#[derive(Clone, Copy, Debug)]
pub enum DriveValue {
    Form(f64),
    Slide(SlideEvent),
}

#[derive(Debug)]
pub enum Event {
    Act(UserAct),
    Press { act: UserAct, seal: String },
    Rows { list: String, from: u32, to: u32 },
    Drive { channel: Arc<str>, value: DriveValue, final_value: bool },
    Link(String),
}

type Row = Option<(SharedString, SharedString)>;
pub(crate) const WRITER_PREFIX: &str = "\0writer:";

#[derive(Clone, Hash, Eq, PartialEq)]
struct WriterKey {
    row: Row,
    cell: Option<(String, Option<String>)>,
    scope: Vec<String>,
    action: String,
    field: Option<String>,
}

#[derive(Hash, Eq, PartialEq)]
struct CellSlider {
    row: Row,
    id: Option<SharedString>,
    action: String,
    channel: String,
}

#[derive(Default)]
pub struct Writers {
    serial: u64,
    stable: HashMap<WriterKey, SharedString>,
    slots: HashMap<usize, SharedString>,
    cells: HashMap<CellSlider, Option<SharedString>>,
    tickets: HashMap<SharedString, Arc<str>>,
    blocked: HashSet<String>,
}

impl Writers {
    pub(crate) fn slider(&self, made: &fuyu_view::Slider, row: &Row, id: &SharedString) -> Option<SharedString> {
        let slot = self.slot(made);
        if slot.is_some() || self.cells.is_empty() || made.bind.is_empty() {
            return slot;
        }
        let key = CellSlider {
            row: row.clone(),
            id: (id.starts_with("cell:") || id.starts_with("total:") || id.as_ref() == "empty").then(|| id.clone()),
            action: made.on.0.clone(),
            channel: made.bind.clone(),
        };
        self.cells.get(&key).cloned().flatten()
    }

    pub(crate) fn slot<T>(&self, control: &T) -> Option<SharedString> {
        self.slots.get(&std::ptr::from_ref(control).addr()).cloned()
    }

    pub(crate) fn ticket(&self, slot: &str) -> Option<&Arc<str>> {
        self.tickets.get(slot).filter(|name| !self.blocked.contains(name.as_ref()))
    }

    pub fn active(&self) -> impl Iterator<Item = &Arc<str>> {
        self.tickets.values().filter(|name| !self.blocked.contains(name.as_ref()))
    }

    pub fn accepts(&self, writer: &Arc<str>) -> bool {
        self.active().any(|current| Arc::ptr_eq(current, writer))
    }

    pub(crate) fn enable(&mut self, name: &str, writable: bool, rebound: bool) {
        let changed = if writable { self.blocked.remove(name) } else { self.blocked.insert(name.to_owned()) };
        if rebound || (changed && writable) {
            for ticket in self.tickets.values_mut().filter(|ticket| ticket.as_ref() == name) {
                *ticket = Arc::from(name);
            }
        }
    }

    pub(crate) fn rebuild(&mut self, sources: &[(Found, Row, bool)]) {
        let mut controls = Vec::new();
        let mut seen = HashSet::new();
        let mut repeated = HashSet::new();
        for (found, row, new) in sources {
            let mut register = |addr, scope: &[&str], cell: Option<Cell>, action: &str, field: Option<&str>, name: &str| {
                let key = WriterKey {
                    row: cell.and_then(|cell| cell.row.map(|id| (cell.table.to_owned().into(), id.to_owned().into()))).or_else(|| row.clone()),
                    cell: cell.map(|cell| (cell.table.to_owned(), cell.column.map(str::to_owned))),
                    scope: scope.iter().map(|key| (*key).to_owned()).collect(),
                    action: action.to_owned(),
                    field: field.map(str::to_owned),
                };
                if !seen.insert(key.clone()) {
                    repeated.insert(key.clone());
                }
                if name.is_empty() {
                    return;
                }
                let copy = cell.map(|cell| CellSlider {
                    row: key.row.clone(),
                    id: cell.direct.then(|| match (cell.row, cell.column) {
                        (Some(row), Some(column)) => format!("cell:{row}:{column}").into(),
                        (None, Some(column)) => format!("total:{column}").into(),
                        (_, None) => "empty".into(),
                    }),
                    action: action.to_owned(),
                    channel: name.to_owned(),
                });
                controls.push((addr, key, *new, name.to_owned(), copy));
            };
            match found {
                Found::Slider(slider, scope, cell) => {
                    register(std::ptr::from_ref(*slider).addr(), scope, *cell, &slider.on.0, None, &slider.bind);
                }
                Found::Form(form, scope) => {
                    for field in form.sections.iter().flat_map(|section| &section.rows) {
                        let name = match &field.control {
                            fuyu_view::Control::Slider { bind, .. } if field.disabled.is_empty() => bind.as_str(),
                            _ => "",
                        };
                        register(std::ptr::from_ref(field).addr(), scope, None, &form.on.0, Some(&field.key), name);
                    }
                }
                _ => {}
            }
        }
        let mut next = Self { serial: self.serial, ..Self::default() };
        for (addr, key, new, name, copy) in controls {
            let stable = !repeated.contains(&key) && match &key.field {
                Some(field) => !field.is_empty(),
                None => !key.action.is_empty() || !key.scope.is_empty() || key.row.is_some() || key.cell.is_some(),
            };
            let before = if stable { self.stable.get(&key) } else if !new { self.slots.get(&addr) } else { None };
            let (slot, ticket) = match before.and_then(|slot| self.tickets.remove_entry(slot)) {
                Some((slot, ticket)) if *ticket == name => (slot, ticket),
                _ => {
                    next.serial += 1;
                    (SharedString::from(format!("{WRITER_PREFIX}{}", next.serial)), Arc::from(name))
                }
            };
            if let Some(copy) = copy {
                if copy.row.is_none() && copy.id.is_none() && copy.action.is_empty() {
                    continue;
                }
                match next.cells.entry(copy) {
                    Entry::Vacant(entry) => { entry.insert(Some(slot.clone())); }
                    Entry::Occupied(mut entry) => {
                        if let Some(previous) = entry.get_mut().take() {
                            next.tickets.remove(&previous);
                        }
                        continue;
                    }
                }
            }
            if stable {
                next.stable.insert(key, slot.clone());
            }
            next.slots.insert(addr, slot.clone());
            next.tickets.insert(slot, ticket);
        }
        *self = next;
    }
}
