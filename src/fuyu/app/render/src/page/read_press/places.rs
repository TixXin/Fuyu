use std::collections::BTreeSet;

use fuyu_view::{Button, Node};
use gpui::EntityId;

use super::{Cell, HashMap, Operation, Page, Rc, ReadPresses, Renew, Row, SharedString, Weak};
use crate::kept::Kept;

#[derive(Clone, Hash, PartialEq, Eq)]
enum Step {
    KeyedStack(String, Option<bool>),
    Stack(String, String, Option<bool>),
    Child(usize, usize),
    Popover(String, bool),
    Input(String, bool),
    Empty,
    List(EntityId, usize),
    Moment(EntityId),
    Part(&'static str),
    Cell(EntityId, SharedString),
    Placeholder(EntityId),
}

#[derive(Hash, PartialEq, Eq)]
pub(super) struct Place {
    path: Vec<Step>,
    row: Row,
    action: String,
    label: String,
    name: String,
}

struct Walk<'a> {
    kept: &'a Kept,
    popovers: &'a HashMap<usize, Rc<Node>>,
    renew: &'a Renew,
    previous: HashMap<Place, Rc<Operation>>,
    current: &'a mut ReadPresses,
    cells: HashMap<Cell, Vec<Weak<Operation>>>,
    path: Vec<Step>,
    row: Row,
    cached: bool,
    cell: Option<SharedString>,
}

impl ReadPresses {
    pub(super) fn rebuild(&mut self, page: &Page, popovers: &HashMap<usize, Rc<Node>>, renew: &Renew) {
        self.sites.clear();
        let previous = std::mem::take(&mut self.live);
        let mut walk = Walk {
            kept: &page.kept, popovers, renew, previous, current: self,
            cells: HashMap::new(), path: Vec::new(), row: None, cached: false, cell: None,
        };
        if let Some(tree) = &page.tree {
            walk.node(tree);
        }
        walk.current.bind_cells(walk.cells);
    }
}

fn sibling(node: &Node) -> Option<(&str, &str, &str, &str)> {
    match node {
        Node::Button(button) => Some(("button", &button.on.0, &button.label, &button.name)),
        Node::Stack(stack) if !stack.key.is_empty() => Some(("key", &stack.key, "", "")),
        Node::Stack(stack) => Some(("stack", &stack.on.0, &stack.title, "")),
        Node::Popover(popover) => Some(("popover", &popover.name, "", "")),
        Node::Empty(_) => Some(("empty", "", "", "")),
        _ => None,
    }
}

impl Walk<'_> {
    fn button(&mut self, button: &Button) {
        if !button.after_reading {
            return;
        }
        let place = Place {
            path: self.path.clone(), row: self.row.clone(),
            action: button.on.0.clone(), label: button.label.clone(), name: button.name.clone(),
        };
        let op = match self.previous.remove(&place) {
            Some(old) if old.button == *button => old,
            _ if self.cached => return,
            _ => {
                self.current.serial += 1;
                Rc::new(Operation { number: self.current.serial, button: button.clone(), row: self.row.clone() })
            }
        };
        if let Some(cell) = &self.cell {
            self.cells.entry((self.row.clone(), cell.clone())).or_default().push(Rc::downgrade(&op));
        } else {
            self.current.sites.insert(std::ptr::from_ref(button).addr(), Rc::downgrade(&op));
        }
        self.current.live.insert(place, op);
    }

    fn child(&mut self, step: Step, child: &Node) {
        self.path.push(step);
        self.node(child);
        self.path.pop();
    }

    fn children(&mut self, nodes: &[Node]) {
        let mut counts = HashMap::new();
        for key in nodes.iter().filter_map(sibling) {
            counts.entry(key).or_insert((0, 0)).1 += 1;
        }
        for node in nodes {
            if let Some((index, count)) = sibling(node).and_then(|key| counts.get_mut(&key)) {
                let step = Step::Child(*index, *count);
                *index += 1;
                self.child(step, node);
            } else {
                self.node(node);
            }
        }
    }

    fn node(&mut self, node: &Node) {
        match node {
            Node::Button(button) => self.button(button),
            Node::Stack(stack) => {
                let step = if stack.key.is_empty() {
                    Step::Stack(stack.on.0.clone(), stack.title.clone(), stack.open)
                } else {
                    Step::KeyedStack(stack.key.clone(), stack.open)
                };
                self.path.push(step);
                self.children(&stack.children);
                self.path.pop();
            }
            Node::Empty(empty) => {
                if let Some(action) = &empty.action {
                    self.path.push(Step::Empty);
                    self.button(action);
                    self.path.pop();
                }
            }
            Node::Popover(popover) => {
                self.child(Step::Popover(popover.name.clone(), false), &popover.trigger);
                let addr = std::ptr::from_ref(popover.as_ref()).addr();
                if let Some(content) = self.popovers.get(&addr) {
                    self.child(Step::Popover(popover.name.clone(), true), content);
                }
            }
            Node::Input(input) => {
                for (after, slot) in [(false, &input.before), (true, &input.after)] {
                    if let Some(slot) = slot && let Some(content) = self.popovers.get(&std::ptr::from_ref(slot.as_ref()).addr()) {
                        self.child(Step::Input(input.key.clone(), after), content);
                    }
                }
            }
            Node::List(list) if self.row.is_none() => self.list(list),
            Node::Timeline(timeline) => self.timeline(timeline),
            Node::Table(table) => self.table(table),
            _ => {}
        }
    }

    fn parts(&mut self, meta: &[Node], inside: &[Node], buttons: &[Button]) {
        for (part, nodes) in [("meta", meta), ("inside", inside)] {
            self.path.push(Step::Part(part));
            self.children(nodes);
            self.path.pop();
        }
        for (index, button) in buttons.iter().enumerate() {
            self.path.push(Step::Child(index, buttons.len()));
            self.button(button);
            self.path.pop();
        }
    }

    fn list(&mut self, list: &fuyu_view::List) {
        let Some(kept) = self.kept.lists.get(&list.id) else { return };
        let entity = kept.end(&list.id).generation.entity;
        if list.total == 0 && list.groups.is_empty() && let Some(empty) = &kept.empty {
            self.child(Step::Placeholder(entity), empty);
        }
        let changed = match self.renew {
            Renew::All => 0..list.rows.len(),
            Renew::Rows(name, range) if name.as_ref() == list.id => range.clone(),
            Renew::Rows(..) => 0..0,
        };
        let mut cached = BTreeSet::new();
        if matches!(self.renew, Renew::Rows(..)) {
            for place in self.previous.keys() {
                if let Some(Step::List(owner, index)) = place.path.get(self.path.len())
                    && *owner == entity && !changed.contains(index)
                {
                    cached.insert(*index);
                }
            }
        }
        for index in changed.clone().chain(cached) {
            let Some(held) = kept.rows.get(&index) else { continue };
            self.cached = !changed.contains(&index);
            let row = &held.row;
            if row.lead.is_none() && row.extra.is_none() && row.meta.is_empty() && row.trail.is_empty() && row.below.is_empty()
                && row.children.is_empty() && !row.buttons.iter().any(|button| button.after_reading)
            {
                continue;
            }
            self.row = Some((list.id.clone().into(), row.id.clone().into()));
            self.path.push(Step::List(entity, index));
            for (part, node) in [("lead", &row.lead), ("extra", &row.extra)] {
                if let Some(node) = node {
                    self.child(Step::Part(part), node);
                }
            }
            for (part, children) in [("trail", &row.trail), ("below", &row.below)] {
                self.path.push(Step::Part(part));
                self.children(children);
                self.path.pop();
            }
            self.parts(&row.meta, &row.children, &row.buttons);
            self.path.pop();
        }
        self.row = None;
        self.cached = false;
    }

    fn timeline(&mut self, timeline: &fuyu_view::Timeline) {
        let Some(kept) = self.kept.timelines.get(&timeline.id) else { return };
        let entity = kept.entity.entity_id();
        if kept.moments.is_empty() && let Some(empty) = &kept.empty {
            self.child(Step::Placeholder(entity), empty);
        }
        for moment in &kept.moments {
            self.row = Some((timeline.id.clone().into(), moment.id.clone().into()));
            self.path.push(Step::Moment(entity));
            self.parts(&moment.meta, &moment.inside, &moment.buttons);
            self.path.pop();
        }
        self.row = None;
    }

    fn table(&mut self, table: &fuyu_view::Table) {
        let Some(kept) = self.kept.tables.get(&table.id) else { return };
        let entity = kept.entity.entity_id();
        if table.rows.is_empty() && let Some(empty) = &kept.empty {
            self.cell = Some(if matches!(empty.as_ref(), Node::Empty(_)) { "action" } else { "empty" }.into());
            self.child(Step::Placeholder(entity), empty);
            self.cell = None;
        }
        let rows = table.rows.iter().map(|row| (Some(&row.id), &row.cells));
        for (row, cells) in rows.chain([(None, &table.totals)]) {
            self.row = row.map(|id| (table.id.clone().into(), id.clone().into()));
            for (column, cell) in table.columns.iter().zip(cells) {
                if let Some(node) = &cell.node {
                    let id: SharedString = match row {
                        Some(row) => format!("cell:{row}:{}", column.id),
                        None => format!("total:{}", column.id),
                    }.into();
                    self.cell = Some(if matches!(node.as_ref(), Node::Empty(_)) { "action".into() } else { id.clone() });
                    self.child(Step::Cell(entity, id), node);
                }
            }
        }
        self.row = None;
        self.cell = None;
    }
}
