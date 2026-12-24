use std::{collections::{BTreeMap, HashSet}, rc::Rc};

use app_kit::{Draw, Size, list::{Group, List, ListDone, ListEvent, ListSpec, Row, Ways}, stack::Stack};
use fuyu_view as view;
use serde_json::Value as Json;
use gpui::{AnyElement, App, AppContext, Context, Entity, IntoElement, ParentElement, SharedString, Subscription, Window, div};

use crate::{at::At, convert, draw, event::Event, page::Page, walk::{Found, stateful, walk}};

pub(crate) struct Held {
    pub row: Rc<view::Row>,
    pub stateful: bool,
}

pub(crate) struct ListKept {
    pub entity: Entity<List>,
    pub rows: BTreeMap<usize, Held>,
    pub empty: Option<Rc<view::Node>>,
    spec: ListSpec,
    wants: Wants,
    _heard: [Subscription; 2],
}

struct Wants {
    many: bool,
    pick: view::Action,
    sort: view::Action,
}

fn picked<'a>(ids: impl IntoIterator<Item = &'a SharedString>) -> Option<Json> {
    Some(Json::Array(ids.into_iter().map(|id| Json::String(id.to_string())).collect()))
}

fn part(row: &Rc<view::Row>, at: &At, id: SharedString, pick: impl Fn(&view::Row) -> Option<&view::Node> + 'static) -> Draw {
    let (row, at) = (Rc::clone(row), at.clone());
    Rc::new(move |window, cx| pick(&row).map_or_else(|| div().into_any_element(), |node| draw::node(node, id.clone(), &at, window, cx)))
}

fn inside(row: &view::Row, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let children: Vec<_> = draw::names("", &row.children).into_iter().zip(&row.children).map(|(id, child)| draw::node(child, id, at, window, cx)).collect();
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
            let draw: Draw = Rc::new(move |window, cx| inside(&row, &at, window, cx));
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
            self.rows.insert(place, Held { row: made, stateful });
        }
        let end = from + drawn.len();
        self.entity.update(cx, |list, cx| list.put_rows(from, drawn, cx));
        end
    }
}

impl Page {
    pub(crate) fn keep_lists(&mut self, cx: &mut Context<Self>) {
        let top = At::top(&self.shared);
        let tree = self.tree.clone();
        let mut lists = Vec::new();
        if let Some(tree) = &tree {
            walk(tree, &mut |found| {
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
            let ways = Ways { many, sorts: made.sorts, digits: made.digits.map(|first| first as usize), ..Ways::default() };
            let wants = Wants { many, pick: made.on_pick.clone(), sort: made.on_sort.clone() };
            if let Some(kept) = self.kept.lists.get_mut(&made.id) {
                kept.spec = spec.clone();
                kept.empty = empty;
                kept.rows.retain(|place, _| *place < total);
                kept.wants = wants;
                kept.entity.update(cx, |list, cx| {
                    list.respec(spec, cx);
                    list.set_ways(ways, cx);
                });
            } else {
                let given = spec.clone();
                let entity = cx.new(|cx| List::new(given, cx));
                entity.update(cx, |list, cx| list.set_ways(ways, cx));
                let id = name.clone();
                let heard = cx.subscribe(&entity, move |page, _, event: &ListEvent, _| page.hear_list(&id, event));
                let id = name.clone();
                let done = cx.subscribe(&entity, move |page, _, event: &ListDone, _| page.hear_done(&id, event));
                self.kept.lists.insert(made.id.clone(), ListKept { entity, rows: BTreeMap::new(), empty, spec, wants, _heard: [heard, done] });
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
        let spec = kept.spec.clone();
        kept.entity.update(cx, |list, cx| list.respec(spec, cx));
        true
    }

    fn hear_done(&mut self, name: &SharedString, event: &ListDone) {
        let Some(kept) = self.kept.lists.get(name.as_ref()) else { return };
        let (at, list) = (At::top(&self.shared), Some(name.to_string()));
        match event {
            ListDone::Picks(ids) => at.tell(&kept.wants.pick, list, None, picked(ids)),
            ListDone::Move { id, before, .. } => {
                let before = before.as_ref().map_or(Json::Null, |before| Json::String(before.to_string()));
                at.tell(&kept.wants.sort, list, Some(id.to_string()), Some(before));
            }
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
