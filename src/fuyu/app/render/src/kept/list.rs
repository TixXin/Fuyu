use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet}, rc::Rc};

use app_kit::{Draw, Size, grid::{Columns, Grid, GridSpec, Look}, list::{Group, List, ListDone, ListEvent, ListSpec, Row, RowMenu, Ways}, stack::Stack};
use fuyu_view as view;
use serde_json::Value as Json;
use gpui::{AnyElement, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, SharedString, Subscription, Window, div};

use crate::{at::At, convert, draw, event::Event, page::Page, walk::{Found, pop, stateful, walk}};

pub(crate) struct Held {
    pub row: Rc<view::Row>,
    pub stateful: bool,
}

type Menus = Rc<RefCell<HashMap<SharedString, Rc<view::Row>>>>;

fn owner(menus: &Menus, rows: &[SharedString]) -> Option<Rc<view::Row>> {
    let menus = menus.borrow();
    rows.iter().find_map(|id| menus.get(id).cloned())
}

fn row_menu(menus: Menus, at: At) -> RowMenu {
    Rc::new(move |rows, _, cx| {
        owner(&menus, rows).and_then(|row| row.menu.as_deref().map(|menu| draw::menu_spec(menu, &at, cx))).unwrap_or_default()
    })
}

#[derive(Clone)]
pub(crate) enum Shown {
    List(Entity<List>),
    Grid(Entity<Grid>),
}

fn grid_spec(spec: ListSpec, cells: view::Cells) -> GridSpec {
    GridSpec {
        name: spec.name,
        total: spec.total,
        groups: spec.groups,
        columns: match cells.columns {
            view::Columns::Count(count) => Columns::Count(count as usize),
            view::Columns::Least(least) => Columns::Least(least),
        },
        look: match cells.look {
            view::Look::Picture => Look::Picture,
            view::Look::Tile => Look::Tile,
        },
        gap: convert::size(cells.gap),
        picks: spec.picks,
        tallest: spec.tallest,
        empty: spec.empty,
    }
}

impl Shown {
    pub fn element(&self) -> AnyElement {
        match self {
            Self::List(list) => list.clone().into_any_element(),
            Self::Grid(grid) => grid.clone().into_any_element(),
        }
    }

    pub fn list(&self) -> Option<Entity<List>> {
        match self {
            Self::List(list) => Some(list.clone()),
            Self::Grid(_) => None,
        }
    }

    pub fn grid(&self) -> Option<Entity<Grid>> {
        match self {
            Self::Grid(grid) => Some(grid.clone()),
            Self::List(_) => None,
        }
    }

    fn respec(&self, spec: ListSpec, cells: Option<view::Cells>, cx: &mut Context<Page>) {
        match self {
            Self::List(list) => list.update(cx, |list, cx| list.respec(spec, cx)),
            Self::Grid(grid) => grid.update(cx, |grid, cx| grid.respec(grid_spec(spec, cells.unwrap_or_default()), cx)),
        }
    }

    fn put_rows(&self, from: usize, rows: Vec<Row>, cx: &mut Context<Page>) {
        match self {
            Self::List(list) => list.update(cx, |list, cx| list.put_rows(from, rows, cx)),
            Self::Grid(grid) => grid.update(cx, |grid, cx| grid.put_rows(from, rows, cx)),
        }
    }

    fn set_ways(&self, ways: Ways, cx: &mut Context<Page>) {
        match self {
            Self::List(list) => list.update(cx, |list, cx| list.set_ways(ways, cx)),
            Self::Grid(grid) => grid.update(cx, |grid, cx| grid.set_ways(ways, cx)),
        }
    }

    fn set_badges(&self, badges: HashMap<SharedString, SharedString>, cx: &mut Context<Page>) {
        if let Self::List(list) = self {
            list.update(cx, |list, cx| list.set_badges(badges, cx));
        }
    }
}

fn hear<T: EventEmitter<ListEvent> + EventEmitter<ListDone> + 'static>(entity: &Entity<T>, name: &SharedString, window: &mut Window, cx: &mut Context<Page>) -> [Subscription; 2] {
    let id = name.clone();
    let heard = cx.subscribe(entity, move |page, _, event: &ListEvent, _| page.hear_list(&id, event));
    let id = name.clone();
    let done = cx.subscribe_in(entity, window, move |page, _, event: &ListDone, window, cx| page.hear_done(&id, event, window, cx));
    [heard, done]
}

pub(crate) struct ListKept {
    pub entity: Shown,
    cells: Option<view::Cells>,
    pub rows: BTreeMap<usize, Held>,
    pub empty: Option<Rc<view::Node>>,
    spec: ListSpec,
    wants: Wants,
    ways: Ways,
    menus: Menus,
    menued: bool,
    _heard: [Subscription; 2],
}

struct Wants {
    many: bool,
    pick: view::Action,
    sort: view::Action,
    rename: view::Action,
    peek: view::Action,
    files: view::Action,
}

fn picked<'a>(ids: impl IntoIterator<Item = &'a SharedString>) -> Option<Json> {
    Some(Json::Array(ids.into_iter().map(|id| Json::String(id.to_string())).collect()))
}

pub(super) fn part<T: 'static>(row: &Rc<T>, at: &At, id: SharedString, pick: impl Fn(&T) -> Option<&view::Node> + 'static) -> Draw {
    let (row, at) = (Rc::clone(row), at.clone());
    Rc::new(move |window, cx| pick(&row).map_or_else(|| div().into_any_element(), |node| draw::node(node, id.clone(), &at, window, cx)))
}

pub(super) fn inside(nodes: &[view::Node], at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let children: Vec<_> = draw::names("", nodes).into_iter().zip(nodes).map(|(id, child)| draw::node(child, id, at, window, cx)).collect();
    Stack::new("inside").gap(Size::S).children(children).into_any_element()
}

fn row(list: &SharedString, made: &Rc<view::Row>, top: &At) -> Row {
    let at = At { row: Some((list.clone(), made.id.clone().into())), ..top.clone() };
    let meta = draw::names("meta:", &made.meta).into_iter().enumerate().map(|(place, id)| part(made, &at, id, move |row| row.meta.get(place)));
    let trail = draw::names("trail:", &made.trail).into_iter().enumerate().map(|(place, id)| part(made, &at, id, move |row| row.trail.get(place)));
    let buttons = draw::button_names("row:", &made.buttons).into_iter().enumerate().map(|(place, id)| {
        let (row, at) = (Rc::clone(made), at.clone());
        let draw: Draw = Rc::new(move |_, _| {
            row.buttons.get(place).map_or_else(|| div().into_any_element(), |button| draw::button(button, id.clone(), &at).into_any_element())
        });
        draw
    });
    Row {
        id: made.id.clone().into(),
        lead: made.lead.is_some().then(|| part(made, &at, "lead".into(), |row| row.lead.as_deref())),
        title: made.title.iter().map(convert::span).collect(),
        meta: meta.collect(),
        extra: made.extra.is_some().then(|| part(made, &at, "extra".into(), |row| row.extra.as_deref())),
        trail: trail.collect(),
        buttons: buttons.collect(),
        presses: !made.on.is_empty(),
        inside: (!made.children.is_empty()).then(|| {
            let (row, at) = (Rc::clone(made), at.clone());
            let draw: Draw = Rc::new(move |window, cx| inside(&row.children, &at, window, cx));
            draw
        }),
    }
}

impl ListKept {
    fn put(&mut self, name: &SharedString, from: usize, rows: impl IntoIterator<Item = view::Row>, top: &At, cx: &mut Context<Page>) -> usize {
        let mut drawn = Vec::new();
        for (place, made) in (from..self.spec.total).zip(rows) {
            let stateful = stateful(&made);
            let made = Rc::new(made);
            drawn.push(row(name, &made, top));
            let id = SharedString::from(made.id.clone());
            if made.menu.is_some() {
                self.menus.borrow_mut().insert(id, Rc::clone(&made));
            } else {
                self.menus.borrow_mut().remove(&id);
            }
            self.rows.insert(place, Held { row: made, stateful });
        }
        let end = from + drawn.len();
        if self.menued == self.menus.borrow().is_empty() {
            self.arm(top, cx);
        }
        self.entity.put_rows(from, drawn, cx);
        end
    }

    fn arm(&mut self, top: &At, cx: &mut Context<Page>) {
        let mut ways = self.ways.clone();
        self.menued = !self.menus.borrow().is_empty();
        if self.menued {
            ways.menu = Some(row_menu(Rc::clone(&self.menus), top.clone()));
        }
        self.entity.set_ways(ways, cx);
    }
}

impl Page {
    pub(crate) fn keep_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let top = At::top(&self.shared);
        let tree = self.tree.clone();
        let mut lists = Vec::new();
        let mut popped = Vec::new();
        if let Some(tree) = &tree {
            walk(tree, &mut |found| match found {
                Found::List(list) => lists.push(list),
                Found::Popover(popover) => pop(popover, &mut popped),
                _ => {}
            });
        }
        for one in &popped {
            walk(&one.content, &mut |found| {
                if let Found::List(list) = found {
                    lists.push(list);
                }
            });
        }
        let mut seen = HashSet::new();
        for made in lists {
            seen.insert(made.id.clone());
            let name = SharedString::from(made.id.clone());
            let empty = made.empty.as_deref().map(|node| Rc::new(node.clone()));
            let spec = ListSpec {
                name: made.name.clone().into(),
                total: made.total as usize,
                groups: made
                    .groups
                    .iter()
                    .map(|group| Group { id: group.id.clone().into(), title: group.title.clone().into(), count: group.count as usize, collapsed: group.collapsed })
                    .collect(),
                picks: made.selection != view::Selection::None,
                tallest: Some(self.tallest),
                empty: empty.clone().map(|node| {
                    let at = top.clone();
                    let draw: Draw = Rc::new(move |window, cx| draw::node(&node, "empty".into(), &at, window, cx));
                    draw
                }),
            };
            let total = spec.total;
            let many = made.selection == view::Selection::Multi;
            let ways = Ways { many, sorts: made.sorts, digits: made.digits.map(|first| first as usize), renames: made.renames, peeks: made.peeks, crosses: made.crosses, takes: made.takes, ..Ways::default() };
            let badges: HashMap<SharedString, SharedString> = made.groups.iter().filter_map(|group| Some((group.id.clone().into(), group.badge.clone()?.into()))).collect();
            let wants = Wants { many, pick: made.on_pick.clone(), sort: made.on_sort.clone(), rename: made.on_rename.clone(), peek: made.on_peek.clone(), files: made.on_files.clone() };
            let cells = made.cells;
            if self.kept.lists.get(&made.id).is_some_and(|kept| kept.cells.is_some() != cells.is_some()) {
                self.kept.lists.remove(&made.id);
            }
            if let Some(kept) = self.kept.lists.get_mut(&made.id) {
                kept.spec = spec.clone();
                kept.empty = empty;
                kept.rows.retain(|place, _| *place < total);
                kept.wants = wants;
                kept.ways = ways;
                *kept.menus.borrow_mut() = kept.rows.values().filter(|held| held.row.menu.is_some()).map(|held| (held.row.id.clone().into(), Rc::clone(&held.row))).collect();
                kept.cells = cells;
                kept.entity.respec(spec, cells, cx);
                kept.entity.set_badges(badges, cx);
                kept.arm(&top, cx);
            } else {
                let given = spec.clone();
                let (entity, heard) = match cells {
                    Some(cells) => {
                        let entity = cx.new(|cx| Grid::new(grid_spec(given, cells), cx));
                        let heard = hear(&entity, &name, window, cx);
                        (Shown::Grid(entity), heard)
                    }
                    None => {
                        let entity = cx.new(|cx| List::new(given, cx));
                        let heard = hear(&entity, &name, window, cx);
                        (Shown::List(entity), heard)
                    }
                };
                entity.set_ways(ways.clone(), cx);
                entity.set_badges(badges, cx);
                let kept = ListKept { entity, cells, rows: BTreeMap::new(), empty, spec, wants, ways, menus: Menus::default(), menued: false, _heard: heard };
                self.kept.lists.insert(made.id.clone(), kept);
            }
            if let Some(kept) = self.kept.lists.get_mut(&made.id)
                && !made.rows.is_empty()
            {
                kept.put(&name, 0, made.rows.iter().cloned(), &top, cx);
            }
        }
        self.kept.lists.retain(|name, _| seen.contains(name));
    }

    pub(crate) fn take_rows(&mut self, list: &str, from: usize, rows: Vec<view::Row>, cx: &mut Context<Self>) -> Option<usize> {
        let top = At::top(&self.shared);
        let kept = self.kept.lists.get_mut(list)?;
        Some(kept.put(&SharedString::from(list.to_owned()), from, rows, &top, cx))
    }

    pub(crate) fn mark_stale(&mut self, list: &str, cx: &mut Context<Self>) -> bool {
        let Some(kept) = self.kept.lists.get(list) else {
            return false;
        };
        kept.entity.respec(kept.spec.clone(), kept.cells, cx);
        true
    }

    fn hear_done(&mut self, name: &SharedString, event: &ListDone, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kept) = self.kept.lists.get(name.as_ref()) else { return };
        let (at, list) = (At::top(&self.shared), Some(name.to_string()));
        match event {
            ListDone::Picks(ids) => at.tell(&kept.wants.pick, list, None, picked(ids)),
            ListDone::Move { id, group, before } => {
                let value = if kept.ways.crosses {
                    serde_json::to_value(view::Moved { group: group.to_string(), before: before.as_ref().map(ToString::to_string) }).ok()
                } else {
                    Some(before.as_ref().map_or(Json::Null, |before| Json::String(before.to_string())))
                };
                at.tell(&kept.wants.sort, list, Some(id.to_string()), value);
            }
            ListDone::Files(paths) => {
                let paths = paths.iter().map(|path| Json::String(path.to_string_lossy().into_owned())).collect();
                at.tell(&kept.wants.files, list, None, Some(Json::Array(paths)));
            }
            ListDone::Menu { rows, item } => {
                let Some(row) = owner(&kept.menus, rows) else { return };
                let Some(item) = row.menu.as_ref().and_then(|menu| menu.find(|one| one.id == item.as_ref())) else { return };
                if item.renames {
                    let id = SharedString::from(row.id.clone());
                    if let Some(entity) = kept.entity.list() {
                        entity.update(cx, |entity, cx| entity.rename(&id, window, cx));
                    }
                } else {
                    at.tell(&item.on, list, rows.first().map(ToString::to_string), picked(rows));
                }
            }
            ListDone::Rename { id, name } => at.tell(&kept.wants.rename, list, Some(id.to_string()), Some(Json::String(name.to_string()))),
            ListDone::Peek { id, on } => at.tell(&kept.wants.peek, list, Some(id.to_string()), Some(Json::Bool(*on))),
            _ => {}
        }
    }

    fn hear_list(&mut self, name: &SharedString, event: &ListEvent) {
        match event {
            ListEvent::Need(range) => {
                let (from, to) = (u32::try_from(range.start), u32::try_from(range.end));
                if let (Ok(from), Ok(to)) = (from, to) {
                    (self.shared.send)(Event::Rows { list: name.to_string(), from, to });
                }
            }
            ListEvent::Press { id, at } => {
                let held = self.kept.lists.get(name.as_ref()).and_then(|kept| {
                    let there = kept.rows.get(at).filter(|held| held.row.id == id.as_ref());
                    there.or_else(|| kept.rows.values().find(|held| held.row.id == id.as_ref()))
                });
                if let Some(held) = held {
                    let at = At { row: Some((name.clone(), id.clone())), ..At::top(&self.shared) };
                    at.act(&held.row.on, None);
                }
            }
            ListEvent::Pick { id, .. } => {
                if let Some(kept) = self.kept.lists.get(name.as_ref()).filter(|kept| !kept.wants.many) {
                    At::top(&self.shared).tell(&kept.wants.pick, Some(name.to_string()), None, picked([id]));
                }
            }
            ListEvent::Fold { .. } | ListEvent::Open { .. } => {}
        }
    }
}
