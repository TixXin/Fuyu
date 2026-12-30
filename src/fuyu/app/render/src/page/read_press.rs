mod places;

#[cfg(test)]
mod tests;

use std::{collections::HashMap, rc::{Rc, Weak}};

use fuyu_view::Button;
use gpui::SharedString;

use super::Page;
use crate::{at::{At, Drawn}, kept::Renew};

type Row = Option<(SharedString, SharedString)>;
type Cell = (Row, SharedString);

struct Operation {
    number: u64,
    button: Button,
    row: Row,
}

struct Copies {
    number: u64,
    members: Vec<Weak<Operation>>,
}

impl Copies {
    fn matches(&self, members: &[Weak<Operation>]) -> bool {
        self.members.len() == members.len() && self.members.iter().zip(members).all(|(a, b)| Weak::ptr_eq(a, b))
    }
}

#[derive(Default)]
pub(crate) struct ReadPresses {
    generation: u64,
    serial: u64,
    live: HashMap<places::Place, Rc<Operation>>,
    sites: HashMap<usize, Weak<Operation>>,
    cells: HashMap<Cell, Rc<Copies>>,
}

impl ReadPresses {
    pub(crate) fn revoke(&mut self) {
        self.generation += 1;
    }

    pub(super) fn forget_rows(&mut self, list: &str) {
        self.live.retain(|_, op| op.row.as_ref().is_none_or(|(name, _)| name != list));
        self.sites.retain(|_, op| op.strong_count() > 0);
    }

    fn bind_cells(&mut self, cells: HashMap<Cell, Vec<Weak<Operation>>>) {
        let mut old = std::mem::take(&mut self.cells);
        for (key, members) in cells {
            let group = match old.remove(&key) {
                Some(group) if group.matches(&members) => group,
                _ => {
                    self.serial += 1;
                    Rc::new(Copies { number: self.serial, members })
                }
            };
            self.cells.insert(key, group);
        }
    }
}

impl At {
    pub(crate) fn reading_was_revoked(&self) -> bool {
        self.shared.drawn.borrow().read_presses.generation > 0
    }

    pub(crate) fn read_press(&self, made: &Button, id: &SharedString) -> Option<(SharedString, impl Fn() + use<>)> {
        let drawn = self.shared.drawn.borrow();
        let presses = &drawn.read_presses;
        let (op, group) = if let Some(site) = presses.sites.get(&std::ptr::from_ref(made).addr()) {
            let op = site.upgrade()?;
            if op.row != self.row || op.button != *made {
                return None;
            }
            (op, None)
        } else {
            let cell = self.menu_cell.as_ref().unwrap_or(id);
            let copies = presses.cells.get(&(self.row.clone(), cell.clone()))?;
            let op = copies.members.iter().filter_map(Weak::upgrade).find(|op| op.button == *made)?;
            (op, Some(copies))
        };
        let generation = presses.generation;
        let number = group.map_or(op.number, |copies| copies.number);
        let id = format!("read-button:{generation}:{number}:{id}").into();
        let group = group.map(Rc::downgrade);
        let active = self.read() && !made.disabled && !made.busy;
        let (at, bound) = (self.clone(), Rc::downgrade(&op));
        Some((id, move || {
            if !active || !at.read() || at.shared.drawn.borrow().read_presses.generation != generation
                || group.as_ref().is_some_and(|copies| copies.strong_count() == 0)
            {
                return;
            }
            if let Some(op) = bound.upgrade() {
                at.press(&op.button.on, &op.button.seal);
            }
        }))
    }
}

impl Page {
    pub(super) fn bind_read_presses(&self, renew: &Renew) {
        if self.shared.still {
            return;
        }
        let Drawn { read_presses, popovers, .. } = &mut *self.shared.drawn.borrow_mut();
        read_presses.rebuild(self, popovers, renew);
    }
}
