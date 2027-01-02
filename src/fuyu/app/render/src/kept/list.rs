mod files;
mod reading;
mod receiver;
mod reorder;

use std::{cell::RefCell, collections::{BTreeMap, HashMap, HashSet}, path::PathBuf, rc::Rc};

use app_kit::{Draw, Size, grid::{Columns, Grid, GridSpec, Look}, list::{Group, List, ListDone, ListEvent, ListSpec, Row, RowMenu, Ways}, stack::Stack, unit};
use fuyu_view as view;
use serde_json::Value as Json;
use gpui::{AnyElement, App, AppContext, Context, Entity, EventEmitter, IntoElement, ParentElement, Pixels, SharedString, Styled, Subscription, Window, div};

use crate::{at::At, convert, draw, event::Event, page::Page, walk::{Found, pop, stateful, walk, walk_moment, walk_row}};
use files::{FileProber, row_files};
use receiver::{Receiver, Target};

pub(crate) struct Held {
    pub row: Rc<view::Row>,
    pub stateful: bool,
}

type ById = Rc<RefCell<HashMap<SharedString, Rc<view::Row>>>>;

fn mark(marked: &ById, id: &SharedString, row: &Rc<view::Row>, has: bool) {
    if has {
        marked.borrow_mut().insert(id.clone(), Rc::clone(row));
    } else {
        marked.borrow_mut().remove(id);
    }
}

fn owner(menus: &ById, rows: &[SharedString], revision: u64) -> Option<(Rc<view::Row>, String)> {
    let menus = menus.borrow();
    rows.iter().enumerate().find_map(|(index, id)| Some((menus.get(id)?.clone(), format!("{revision}:{index}:"))))
}

fn row_menu(menus: ById, at: At, revision: u64) -> RowMenu {
    Rc::new(move |rows, _, cx| {
        let Some((row, prefix)) = owner(&menus, rows, revision) else { return Default::default() };
        let Some(menu) = row.menu.as_deref() else { return Default::default() };
        let mut spec = draw::menu_spec(menu, &at, cx);
        reorder::tag_menu(&mut spec.groups, &prefix);
        spec
    })
}

#[derive(Clone)]
pub(crate) enum Shown {
    List(Target<List>),
    Grid(Target<Grid>),
}

fn falls(cells: Option<view::Cells>) -> bool {
    cells.is_some_and(|cells| cells.look == view::Look::Waterfall)
}

fn grid_spec(spec: ListSpec, cells: view::Cells, ratios: &[f32]) -> GridSpec {
    GridSpec {
        name: spec.name,
        total: spec.total,
        groups: spec.groups,
        columns: match cells.columns {
            view::Columns::Count(count) => Columns::Count(count as usize),
            view::Columns::Least(least) => Columns::Least(least),
            _ => Columns::Count(1),
        },
        look: match cells.look {
            view::Look::Picture => Look::Picture,
            view::Look::Tile => Look::Tile,
            view::Look::Waterfall => Look::Waterfall,
            _ => Look::Picture,
        },
        gap: convert::size(cells.gap),
        ratios: ratios.into(),
        picks: spec.picks,
        tallest: spec.tallest,
        empty: spec.empty,
    }
}

impl Shown {
    pub fn element(&self) -> AnyElement {
        match self {
            Self::List(list) => list.element(),
            Self::Grid(grid) => grid.element(),
        }
    }

    pub fn list(&self) -> Option<Entity<List>> {
        match self {
            Self::List(list) => Some(list.entity.clone()),
            Self::Grid(_) => None,
        }
    }

    pub fn grid(&self) -> Option<Entity<Grid>> {
        match self {
            Self::Grid(grid) => Some(grid.entity.clone()),
            Self::List(_) => None,
        }
    }

    pub fn box_height(&self, cx: &App) -> Pixels {
        match self {
            Self::List(list) => list.entity.read(cx).box_height(),
            Self::Grid(grid) => grid.entity.read(cx).box_height(),
        }
    }

    pub fn set_tallest(&self, tallest: f32, cx: &mut Context<Page>) {
        match self {
            Self::List(list) => list.update(cx, |list, cx| list.set_tallest(tallest, cx)),
            Self::Grid(grid) => grid.update(cx, |grid, cx| grid.set_tallest(tallest, cx)),
        }
    }

    fn respec(&self, spec: ListSpec, cells: Option<view::Cells>, ratios: &[f32], cx: &mut Context<Page>) {
        match self {
            Self::List(list) => list.update(cx, |list, cx| list.respec(spec, cx)),
            Self::Grid(grid) => grid.update(cx, |grid, cx| grid.respec(grid_spec(spec, cells.unwrap_or_default(), ratios), cx)),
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
    ratios: Vec<f32>,
    pub rows: BTreeMap<usize, Rc<Held>>,
    positions: HashMap<SharedString, usize>,
    revision: u64,
    fresh: HashSet<usize>,
    pub(super) controls_changed: bool,
    pub empty: Option<Rc<view::Node>>,
    spec: ListSpec,
    wants: Wants,
    receiver: Option<Rc<Receiver>>,
    ways: Ways,
    menus: ById,
    menued: bool,
    files: ById,
    filed: bool,
    prober: FileProber,
    keys_from: Option<String>,
    _heard: [Subscription; 2],
}

struct Wants {
    many: bool,
    pick: view::Action,
    sort: view::Action,
    rename: view::Action,
    peek: view::Action,
    dragged: view::Action,
}

fn picked<'a>(ids: impl IntoIterator<Item = &'a SharedString>) -> Option<Json> {
    Some(Json::Array(ids.into_iter().map(|id| Json::String(id.to_string())).collect()))
}

pub(super) fn part<T: 'static>(row: &Rc<T>, at: &At, id: SharedString, pick: impl Fn(&T) -> Option<&view::Node> + 'static) -> Draw {
    let (row, at) = (Rc::clone(row), at.clone());
    Rc::new(move |window, cx| pick(&row).map_or_else(|| div().into_any_element(), |node| draw::node(node, id.clone(), &at, window, cx)))
}

const TRAIL_CHART: f32 = 64.0;

fn trailing<T: 'static>(row: &Rc<T>, at: &At, id: SharedString, pick: impl Fn(&T) -> Option<&view::Node> + 'static) -> Draw {
    let narrow = pick(row).is_some_and(|node| matches!(node, view::Node::Chart(_)));
    let drawn = part(row, at, id, pick);
    if !narrow {
        return drawn;
    }
    Rc::new(move |window, cx| div().flex_none().w(unit(TRAIL_CHART)).child(drawn(window, cx)).into_any_element())
}

pub(super) fn inside(nodes: &[view::Node], at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let children: Vec<_> = draw::names("", nodes).into_iter().zip(nodes).map(|(id, child)| draw::node(child, id, at, window, cx)).collect();
    Stack::new("inside").gap(Size::S).children(children).into_any_element()
}

fn row(list: &SharedString, made: &Rc<view::Row>, top: &At) -> Row {
    let at = At { row: Some((list.clone(), made.id.clone().into())), ..top.clone() };
    let meta = draw::names("meta:", &made.meta).into_iter().enumerate().map(|(place, id)| part(made, &at, id, move |row| row.meta.get(place)));
    let trail = draw::names("trail:", &made.trail).into_iter().enumerate().map(|(place, id)| trailing(made, &at, id, move |row| row.trail.get(place)));
    let below = draw::names("below:", &made.below).into_iter().enumerate().map(|(place, id)| trailing(made, &at, id, move |row| row.below.get(place)));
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
        below: below.collect(),
        card: made.card.map(convert::tone),
        keeps: made.keeps.map(usize::from),
        buttons: buttons.collect(),
        presses: !made.on.is_empty(),
        doubles: !made.on_double.is_empty(),
        inside: (!made.children.is_empty()).then(|| {
            let (row, at) = (Rc::clone(made), at.clone());
            let draw: Draw = Rc::new(move |window, cx| inside(&row.children, &at, window, cx));
            draw
        }),
    }
}

fn collect_ids<'a>(found: Found<'a>, ids: &mut Vec<&'a str>) {
    let empty = match found {
        Found::Input(input) => {
            ids.push(&input.key);
            for node in [&input.before, &input.after].into_iter().flatten() {
                walk(node, &mut |found| collect_ids(found, ids));
            }
            None
        }
        Found::Chat(chat) => {
            ids.push(&chat.id);
            None
        }
        Found::Textarea(area) => {
            ids.push(&area.key);
            None
        }
        Found::List(list) => {
            ids.push(&list.id);
            list.empty.as_deref()
        }
        Found::Table(table) => {
            ids.push(&table.id);
            table.empty.as_deref()
        }
        Found::Timeline(timeline) => {
            ids.push(&timeline.id);
            for moment in &timeline.moments {
                walk_moment(moment, &mut |found| collect_ids(found, ids));
            }
            timeline.empty.as_deref()
        }
        Found::Popover(popover) => Some(popover.content.as_ref()),
        _ => None,
    };
    if let Some(node) = empty {
        walk(node, &mut |found| collect_ids(found, ids));
    }
}

impl ListKept {
    fn clashes(&self, list: &view::List, claimed: &[usize]) -> bool {
        let total = list.total as usize;
        let retained = list.rows.len().min(total)..total;
        claimed.iter().any(|at| retained.contains(at))
            || list.rows.iter().any(|row| self.positions.get(row.id.as_str()).is_some_and(|at| retained.contains(at)))
            || (list.selection != view::Selection::None && !self.spec.picks
                && self.rows.range(retained).any(|(_, held)| held.row.check_title(true).is_err()))
    }

    fn stale(&mut self) {
        self.invalidate_file_targets();
        self.revision += 1;
        self.fresh.clear();
        std::mem::take(&mut self.menus).borrow_mut().clear();
        std::mem::take(&mut self.files).borrow_mut().clear();
    }

    fn fresh_place(&self, id: &SharedString) -> Option<usize> {
        self.positions.get(id).copied().filter(|place| self.fresh.contains(place))
    }

    pub(super) fn current_slot(&self, id: &SharedString) -> Option<(u64, usize)> {
        Some((self.revision, self.fresh_place(id)?))
    }

    pub(super) fn awaiting(&self, id: &SharedString, revision: u64) -> bool {
        self.revision == revision && self.fresh.len() < self.spec.total && !self.positions.contains_key(id)
    }

    fn invalidate_file_targets(&mut self) {
        if let Some(revision) = &mut self.ways.file_target_revision {
            *revision += 1;
        }
    }

    fn file_target(&self, id: &SharedString, revision: u64) -> Option<String> {
        if self.ways.file_target_revision != Some(revision) {
            return None;
        }
        let held = self.rows.get(&self.fresh_place(id)?)?;
        (held.row.id == id.as_ref()).then(|| id.to_string())
    }

    fn put(&mut self, name: &SharedString, from: usize, rows: impl IntoIterator<Item = view::Row>, top: &At, cx: &mut Context<Page>) -> usize {
        let mut drawn = Vec::new();
        let mut to_probe = Vec::new();
        let mut replaced_target = false;
        self.controls_changed = false;
        for (place, made) in (from..self.spec.total).zip(rows) {
            let stateful = stateful(&made);
            let made = Rc::new(made);
            let held = Rc::new(Held { row: Rc::clone(&made), stateful });
            drawn.push(reorder::while_cached(row(name, &made, top), &held));
            let id = SharedString::from(made.id.clone());
            let old = self.remove_at(place);
            mark(&self.menus, &id, &made, made.menu.is_some());
            mark(&self.files, &id, &made, !made.files.is_empty());
            to_probe.extend(made.files.iter().map(PathBuf::from).filter(|path| path.is_absolute()));
            self.positions.insert(id, place);
            let new = self.fresh.insert(place);
            replaced_target |= self.ways.takes && !new;
            self.rows.insert(place, held);
            self.controls_changed |= stateful || old.is_some_and(|old| old.stateful);
        }
        if !to_probe.is_empty() {
            self.prober.probe(to_probe, &self.files, cx);
        }
        let end = from + drawn.len();
        if replaced_target {
            self.invalidate_file_targets();
        }
        if replaced_target || self.menued == self.menus.borrow().is_empty() || self.filed == self.files.borrow().is_empty() {
            self.arm(top, cx);
        }
        self.entity.put_rows(from, drawn, cx);
        end
    }

    fn arm(&mut self, top: &At, cx: &mut Context<Page>) {
        let mut ways = self.ways.clone();
        self.menued = !self.menus.borrow().is_empty();
        if self.menued {
            ways.menu = Some(row_menu(Rc::clone(&self.menus), top.clone(), self.revision));
        }
        self.filed = !self.files.borrow().is_empty();
        if self.filed {
            ways.files = Some(row_files(Rc::clone(&self.files), self.prober.state()));
        }
        self.entity.set_ways(ways, cx);
    }
}

impl Page {
    pub(crate) fn keep_lists(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.kept.row_drafts.clear();
        let top = At::top(&self.shared);
        let tree = self.tree.clone();
        let mut lists = Vec::new();
        let mut popped = Vec::new();
        let mut ids = Vec::new();
        if let Some(tree) = &tree {
            walk(tree, &mut |found| collect_ids(found, &mut ids));
            walk(tree, &mut |found| match found {
                Found::List(list) => lists.push(list),
                found => pop(&found, &mut popped),
            });
        }
        for one in &popped {
            walk(&one.content, &mut |found| {
                if let Found::List(list) = found {
                    lists.push(list);
                }
            });
        }
        self.kept.page_ids = ids.iter().map(|id| (*id).to_owned()).collect();
        for list in &lists {
            for row in &list.rows {
                walk_row(row, &mut |found| collect_ids(found, &mut ids));
            }
        }
        let mut claimed = HashMap::<SharedString, Vec<usize>>::new();
        for key in ids {
            if let Some((name, id)) = self.shared.typing.borrow().get(key).and_then(|typing| typing.row.as_ref())
                && let Some(place) = self.kept.lists.get(name.as_ref()).and_then(|kept| kept.positions.get(id))
            {
                claimed.entry(name.clone()).or_default().push(*place);
            }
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
            let ways = Ways { many, sorts: made.sorts, digits: made.digits.map(|first| first as usize), renames: made.renames, peeks: made.peeks, crosses: made.crosses, takes: made.takes && !top.still, file_target_revision: Some(0), ..Ways::default() };
            let badges: HashMap<SharedString, SharedString> = made.groups.iter().filter_map(|group| Some((group.id.clone().into(), group.badge.clone()?.into()))).collect();
            let wants = Wants { many, pick: made.on_pick.clone(), sort: made.on_sort.clone(), rename: made.on_rename.clone(), peek: made.on_peek.clone(), dragged: made.on_dragged.clone() };
            let cells = made.cells;
            let taken = claimed.get(&name).map(Vec::as_slice).unwrap_or_default();
            if self.kept.lists.get(&made.id).is_some_and(|kept| kept.cells.is_some() != cells.is_some() || falls(kept.cells) != falls(cells) || kept.clashes(made, taken)) {
                self.kept.lists.remove(&made.id);
            }
            if let Some(kept) = self.kept.lists.get_mut(&made.id) {
                kept.spec = spec.clone();
                kept.empty = empty;
                kept.rows.retain(|place, _| *place < total);
                kept.positions.retain(|_, place| *place < total);
                kept.wants = wants;
                kept.ways = Ways { file_target_revision: kept.ways.file_target_revision, ..ways };
                kept.stale();
                kept.cells = cells;
                kept.ratios = made.ratios.clone();
                kept.keys_from = made.keys_from.clone();
                kept.entity.respec(spec, cells, &made.ratios, cx);
                kept.entity.set_badges(badges, cx);
                kept.arm(&top, cx);
            } else {
                let given = spec.clone();
                let (entity, heard) = match cells {
                    Some(cells) => {
                        let entity = cx.new(|cx| Grid::new(grid_spec(given, cells, &made.ratios), cx));
                        let heard = hear(&entity, &name, window, cx);
                        (Shown::Grid(Target::new(entity)), heard)
                    }
                    None => {
                        let entity = cx.new(|cx| List::new(given, cx));
                        let heard = hear(&entity, &name, window, cx);
                        (Shown::List(Target::new(entity)), heard)
                    }
                };
                entity.set_ways(ways.clone(), cx);
                entity.set_badges(badges, cx);
                let kept = ListKept {
                    entity, cells, ratios: made.ratios.clone(), rows: BTreeMap::new(), positions: HashMap::new(), revision: 0, fresh: HashSet::new(), controls_changed: false,
                    empty, spec, wants, receiver: None, ways, menus: ById::default(), menued: false, files: ById::default(), filed: false, prober: FileProber::default(),
                    keys_from: made.keys_from.clone(), _heard: heard,
                };
                self.kept.lists.insert(made.id.clone(), kept);
            }
            if let Some(kept) = self.kept.lists.get_mut(&made.id) {
                kept.receive(&name, &made.on_files, &self.shared);
                if !made.rows.is_empty() {
                    kept.put(&name, 0, made.rows.iter().cloned(), &top, cx);
                }
            }
        }
        self.kept.lists.retain(|name, _| seen.contains(name));
    }

    pub(crate) fn feed_lists(&mut self, cx: &mut Context<Self>) {
        for kept in self.kept.lists.values() {
            if let Some(list) = kept.entity.list() {
                let input = kept.keys_from.as_ref().and_then(|key| self.kept.inputs.get(key)).map(|input| &input.entity);
                list.update(cx, |list, cx| list.fed_by(input, cx));
            }
        }
    }

    pub(crate) fn take_rows(&mut self, list: &str, from: usize, rows: Vec<view::Row>, cx: &mut Context<Self>) -> Option<usize> {
        let name = SharedString::from(list.to_owned());
        let displaced = self.displaced_rows(&name, from, &rows)?;
        let mut controls_changed = false;
        for (source, place) in displaced {
            if let Some(kept) = self.kept.lists.get_mut(source.as_ref()) {
                controls_changed |= kept.remove_at(place).is_some_and(|old| old.stateful);
            }
        }
        let top = At::top(&self.shared);
        let kept = self.kept.lists.get_mut(list)?;
        let end = kept.put(&name, from, rows, &top, cx);
        kept.controls_changed |= controls_changed;
        Some(end)
    }

    pub fn rows_failed(&mut self, list: &str, from: u32, cx: &mut Context<Self>) {
        let Some(kept) = self.kept.lists.get(list) else { return };
        match &kept.entity {
            Shown::List(list) => list.update(cx, |list, cx| list.rows_failed(from as usize, cx)),
            Shown::Grid(grid) => grid.update(cx, |grid, cx| grid.rows_failed(from as usize, cx)),
        }
    }

    pub(crate) fn mark_stale(&mut self, list: &str, cx: &mut Context<Self>) -> bool {
        let Some(kept) = self.kept.lists.get_mut(list) else {
            return false;
        };
        self.kept.row_drafts.forget(list);
        kept.stale();
        kept.arm(&At::top(&self.shared), cx);
        kept.entity.respec(kept.spec.clone(), kept.cells, &kept.ratios, cx);
        true
    }

    fn hear_done(&mut self, name: &SharedString, event: &ListDone, window: &mut Window, cx: &mut Context<Self>) {
        let Some(kept) = self.kept.lists.get(name.as_ref()) else { return };
        let (at, list) = (At::top(&self.shared), Some(name.to_string()));
        match event {
            ListDone::Picks(ids) => at.tell(&kept.wants.pick, list, None, picked(ids)),
            ListDone::Move { id, group, before } => {
                let value = if kept.ways.crosses {
                    serde_json::to_value(view::Moved::new().with_group(group.to_string()).with_before(before.as_ref().map(ToString::to_string))).ok()
                } else {
                    Some(before.as_ref().map_or(Json::Null, |before| Json::String(before.to_string())))
                };
                at.tell(&kept.wants.sort, list, Some(id.to_string()), value);
            }
            ListDone::FilesOn { id, revision, paths } => kept.dropped_on(id, *revision, paths),
            ListDone::Double(id) => {
                let held = kept.fresh_place(id).and_then(|place| kept.rows.get(&place));
                if let Some(held) = held {
                    let at = At { row: Some((name.clone(), id.clone())), ..At::top(&self.shared) };
                    at.act(&held.row.on_double, None);
                }
            }
            ListDone::Dragged(rows) => {
                let gone: Vec<_> = rows.iter().filter(|row| kept.files.borrow().contains_key(*row)).cloned().collect();
                if !gone.is_empty() {
                    at.tell(&kept.wants.dragged, list, None, picked(&gone));
                }
            }
            ListDone::Menu { rows, item } => {
                if !rows.iter().all(|id| kept.fresh_place(id).is_some()) {
                    return;
                }
                let Some((row, prefix)) = owner(&kept.menus, rows, kept.revision) else { return };
                let Some(item) = item.strip_prefix(&prefix) else { return };
                let Some(item) = row.menu.as_ref().and_then(|menu| draw::menu_item(&menu.groups, item)) else { return };
                if item.renames {
                    let id = SharedString::from(row.id.clone());
                    match &kept.entity {
                        Shown::List(list) => list.update(cx, |list, cx| list.rename(&id, window, cx)),
                        Shown::Grid(grid) => grid.update(cx, |grid, cx| grid.rename(&id, window, cx)),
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
            ListEvent::Press { id, .. } => {
                let held = self.kept.lists.get(name.as_ref()).and_then(|kept| kept.rows.get(&kept.fresh_place(id)?));
                if let Some(held) = held {
                    let at = At { row: Some((name.clone(), id.clone())), ..At::top(&self.shared) };
                    at.act(&held.row.on, None);
                }
            }
            ListEvent::Pick { id, .. } => {
                if let Some(kept) = self.kept.lists.get(name.as_ref()).filter(|kept| !kept.wants.many && kept.fresh_place(id).is_some()) {
                    At::top(&self.shared).tell(&kept.wants.pick, Some(name.to_string()), None, picked([id]));
                }
            }
            ListEvent::Fold { .. } | ListEvent::Open { .. } => {}
        }
    }
}

#[cfg(test)]
mod drop_tests;

#[cfg(test)]
mod tests {
    use super::{files::{FileProbes, dragged}, *};

    #[test]
    fn the_picked_rows_give_their_files_in_order_and_default_to_files_before_probing() {
        let full = |name: &str| std::env::temp_dir().join(name);
        let row = |id: &str, files: &[String]| (SharedString::from(id.to_owned()), Rc::new(view::row_item(id, id).files(files.iter().cloned())));
        let text = |name: &str| full(name).to_string_lossy().into_owned();
        let marked = ById::new(RefCell::new(HashMap::from([row("a", &[text("1.png"), "relative.png".into()]), row("b", &[text("2.png"), text("3.png")])])));
        let probes = RefCell::new(FileProbes::default());
        assert_eq!(
            dragged(&marked, &probes, &["b".into(), "missing".into(), "a".into()]),
            [(full("2.png"), false), (full("3.png"), false), (full("1.png"), false)]
        );
        assert!(dragged(&marked, &probes, &["missing".into()]).is_empty());
    }

    #[gpui::test]
    fn row_files_default_to_files_before_background_probe_and_update_once_probed(cx: &mut gpui::TestAppContext) {
        let root = std::env::temp_dir().join(format!(
            "fuyu-row-files-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |elapsed| elapsed.as_nanos())
        ));
        let folder = root.join("folder");
        let file = root.join("note.txt");
        let absent = root.join("absent.txt");
        std::fs::create_dir_all(&folder).unwrap();
        std::fs::write(&file, b"ok").unwrap();

        cx.update(|cx| app_kit::install(app_kit::Theme::new(&app_kit::Spec::default()), cx));
        let (page, cx) = cx.add_window_view(|_, _| Page::new(|_| {}));
        let tree = view::List::of("items", [view::row_item("r0", "Items").files([
            folder.to_string_lossy().into_owned(),
            file.to_string_lossy().into_owned(),
            absent.to_string_lossy().into_owned(),
        ])]);
        let before = cx.update(|window, cx| {
            page.update(cx, |page, cx| {
                page.set(tree.into(), window, cx);
                let kept = page.kept.lists.get("items").unwrap();
                files::dragged(&kept.files, &kept.prober.state(), &["r0".into()])
            })
        });
        assert_eq!(
            before,
            [
                (folder.clone(), false),
                (file.clone(), false),
                (absent, false),
            ]
        );

        cx.run_until_parked();
        let after = cx.update(|_, cx| {
            let page = page.read(cx);
            let kept = page.kept.lists.get("items").unwrap();
            files::dragged(&kept.files, &kept.prober.state(), &["r0".into()])
        });
        let _ = std::fs::remove_dir_all(&root);
        assert_eq!(after, [(folder, true), (file, false)]);
    }
}
