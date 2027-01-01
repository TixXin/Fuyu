use fuyu_view as view;

use super::{Declaration, HashMap, Kept, Menus, Node, Path, Place, Rc, Renew, Row, Site, Step};

type Places<'a> = HashMap<Place, Vec<Declaration<&'a view::Menu>>>;

#[derive(Clone, Copy)]
enum Source<'a> {
    Current,
    Cached,
    TableCopy(&'a str),
}

pub(super) fn collect<'a>(tree: &'a Node, kept: &'a Kept, popovers: &'a HashMap<usize, Rc<Node>>, renew: &Renew, previous: &Menus) -> Places<'a> {
    let mut walk = Walk { kept, popovers, renew, previous, path: Vec::new(), places: HashMap::new() };
    walk.node(tree, &None, Source::Current);
    walk.places
}

struct Walk<'a, 'b> {
    kept: &'a Kept,
    popovers: &'a HashMap<usize, Rc<Node>>,
    renew: &'b Renew,
    previous: &'b Menus,
    path: Path,
    places: Places<'a>,
}

fn sibling(node: &Node) -> Option<(&str, &str, &str)> {
    match node {
        Node::Menu(menu) => Some(("menu", &menu.name, &menu.label)),
        Node::Stack(stack) if !stack.key.is_empty() => Some(("key", &stack.key, "")),
        Node::Stack(stack) => Some(("stack", &stack.on.0, &stack.title)),
        Node::Popover(popover) => Some(("popover", &popover.name, "")),
        _ => None,
    }
}

fn place(name: &str, id: &str) -> Row {
    Some((name.to_owned().into(), id.to_owned().into()))
}

impl<'a> Walk<'a, '_> {
    fn menu(&mut self, menu: &'a view::Menu, row: &Row, source: Source) {
        let (site, path) = match source {
            Source::TableCopy(id) => (Site::TableCopy(id.to_owned().into(), menu.name.clone(), menu.label.clone()), self.path.clone()),
            _ => (Site::Original(self.path.clone()), Vec::new()),
        };
        let place = Place { row: row.clone(), site };
        if matches!(source, Source::Cached) && !self.previous.live.contains_key(&place) {
            return;
        }
        self.places.entry(place).or_default().push(Declaration { path, menu });
    }

    fn children(&mut self, nodes: &'a [Node], row: &Row, source: Source) {
        let mut counts = HashMap::new();
        for key in nodes.iter().filter_map(sibling) {
            counts.entry(key).or_insert((0, 0)).1 += 1;
        }
        for node in nodes {
            if let Some((index, count)) = sibling(node).and_then(|key| counts.get_mut(&key)) {
                let part = Step::Child(*index, *count);
                *index += 1;
                self.child(part, node, row, source);
            } else {
                self.node(node, row, source);
            }
        }
    }

    fn child(&mut self, part: Step, node: &'a Node, row: &Row, source: Source) {
        self.path.push(part);
        self.node(node, row, source);
        self.path.pop();
    }

    fn node(&mut self, node: &'a Node, row: &Row, source: Source) {
        match node {
            Node::Menu(menu) => {
                self.path.push(Step::Menu(menu.name.clone(), menu.label.clone()));
                self.menu(menu, row, source);
                self.path.pop();
            }
            Node::Stack(stack) => {
                self.path.push(if stack.key.is_empty() {
                    Step::Stack {
                        name: stack.name.clone().into(), title: stack.title.clone().into(),
                        action: stack.on.0.clone().into(), open: stack.open,
                    }
                } else {
                    Step::KeyedStack(stack.key.clone().into(), stack.open)
                });
                self.children(&stack.children, row, source);
                self.path.pop();
            }
            Node::Popover(popover) => {
                self.child(Step::Popover(popover.name.clone(), false), &popover.trigger, row, source);
                if let Some(content) = self.popovers.get(&std::ptr::from_ref(popover.as_ref()).addr()) {
                    self.child(Step::Popover(popover.name.clone(), true), content, row, source);
                }
            }
            Node::Input(input) => {
                for (after, slot) in [(false, &input.before), (true, &input.after)] {
                    if let Some(slot) = slot && let Some(content) = self.popovers.get(&std::ptr::from_ref(slot.as_ref()).addr()) {
                        self.child(Step::Input(input.key.clone(), after), content, row, source);
                    }
                }
            }
            Node::List(list) => self.list(list),
            Node::Table(table) => self.table(table),
            Node::Timeline(timeline) => self.timeline(timeline),
            _ => {}
        }
    }

    fn list(&mut self, list: &view::List) {
        let Some(kept) = self.kept.lists.get(&list.id) else { return };
        let entity = kept.end(&list.id).generation.entity;
        if list.total == 0 && list.groups.is_empty() && let Some(empty) = &kept.empty {
            self.child(Step::Empty(entity), empty, &None, Source::Current);
        }
        for (&index, held) in &kept.rows {
            if !held.stateful {
                continue;
            }
            let source = match self.renew {
                Renew::All if index >= list.rows.len() => continue,
                Renew::Rows(name, range) if name.as_ref() != list.id || !range.contains(&index) => Source::Cached,
                _ => Source::Current,
            };
            let row = &held.row;
            let at = place(&list.id, &row.id);
            self.path.push(Step::Row(entity, index));
            for (part, child) in [("lead", &row.lead), ("extra", &row.extra)] {
                if let Some(node) = child {
                    self.child(Step::Part(part), node, &at, source);
                }
            }
            for (part, children) in [("meta", &row.meta), ("trail", &row.trail), ("below", &row.below), ("inside", &row.children)] {
                self.path.push(Step::Part(part));
                self.children(children, &at, source);
                self.path.pop();
            }
            self.path.pop();
        }
    }

    fn timeline(&mut self, timeline: &view::Timeline) {
        let Some(kept) = self.kept.timelines.get(&timeline.id) else { return };
        let entity = kept.entity.entity_id();
        if kept.moments.is_empty() && let Some(empty) = &kept.empty {
            self.child(Step::Empty(entity), empty, &None, Source::Current);
        }
        for moment in &kept.moments {
            let at = place(&timeline.id, &moment.id);
            self.path.push(Step::Moment(entity));
            for (part, children) in [("meta", &moment.meta), ("inside", &moment.inside)] {
                self.path.push(Step::Part(part));
                self.children(children, &at, Source::Current);
                self.path.pop();
            }
            self.path.pop();
        }
    }

    fn table(&mut self, table: &'a view::Table) {
        let Some(kept) = self.kept.tables.get(&table.id) else { return };
        let entity = kept.entity.entity_id();
        if table.rows.is_empty() && let Some(empty) = &kept.empty {
            self.child(Step::Empty(entity), empty, &None, Source::TableCopy("empty"));
        }
        let rows = table.rows.iter().map(|row| (place(&table.id, &row.id), &row.cells));
        for (at, cells) in rows.chain([(None, &table.totals)]) {
            for (column, cell) in table.columns.iter().zip(cells) {
                if let Some(node) = &cell.node {
                    let id = match &at {
                        Some((_, row)) => format!("cell:{row}:{}", column.id),
                        None => format!("total:{}", column.id),
                    };
                    self.child(Step::Cell(entity, column.id.clone()), node, &at, Source::TableCopy(&id));
                }
            }
        }
    }
}
