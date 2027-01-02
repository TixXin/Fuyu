use std::{collections::HashMap, rc::Rc};

use app_kit::{Draw, Theme, table::{Cell, Column, Key, Line, Side, Sort, Table, TableEvent, TableSpec, Width}};
use fuyu_view as view;
use gpui::{AppContext, Context, Entity, SharedString, Subscription, Task};
use serde_json::json;

use crate::{at::At, convert, draw, page::Page, walk::{Found, pop, walk}};

pub(crate) struct TableKept {
    pub entity: Entity<Table>,
    pub empty: Option<Rc<view::Node>>,
    made: view::Table,
    resize_gen: u64,
    resizing: HashMap<SharedString, Task<()>>,
    _heard: Subscription,
}

fn cell(made: &view::TableCell, id: SharedString, at: &At) -> Cell {
    let mut cell = match &made.node {
        Some(node) => {
            let (node, at) = (Rc::new(node.as_ref().clone()), at.clone());
            let draw: Draw = Rc::new(move |window, cx| draw::node(&node, id.clone(), &at, window, cx));
            Cell::draw(made.text.clone(), draw)
        }
        None => Cell::words(made.text.clone()),
    };
    if let Some(number) = made.number {
        cell = cell.by(Key::Number(number));
    } else if made.text.is_empty() {
        cell = cell.by(Key::None);
    }
    if made.tone != view::Tone::Plain {
        cell = cell.tone(convert::tone(made.tone));
    }
    cell
}

fn column(made: &view::TableColumn) -> Column {
    let mut column = Column::new(made.id.clone(), made.title.clone())
        .side(match made.side {
            view::ColumnSide::Start => Side::Start,
            view::ColumnSide::Center => Side::Center,
            view::ColumnSide::End => Side::End,
            _ => Side::Start,
        })
        .width(match made.width {
            view::ColumnWidth::Fixed(wide) => Width::Fixed(wide),
            view::ColumnWidth::Share(share) => Width::Share(share),
            _ => Width::Share(1.0),
        });
    if made.least > 0 {
        column = column.least(made.least as f32);
    }
    if made.sorts {
        column = column.sorts();
    }
    column
}

fn widths(made: &view::Table) -> HashMap<SharedString, f32> {
    made.columns.iter().filter_map(|column| Some((column.id.clone().into(), column.wide?))).collect()
}

fn same_columns(a: &view::Table, b: &view::Table) -> bool {
    a.columns.len() == b.columns.len() && a.columns.iter().zip(&b.columns).all(|(left, right)| left.id == right.id)
}

fn spec(made: &view::Table, sort: Option<&view::Sort>, empty: Option<&Rc<view::Node>>, top: &At, tallest: f32) -> TableSpec {
    let name = SharedString::from(made.id.clone());
    let lines = made.rows.iter().map(|row| {
        let at = At { row: Some((name.clone(), row.id.clone().into())), ..top.clone() };
        let cells = row.cells.iter().zip(&made.columns).map(|(one, column)| cell(one, format!("cell:{}:{}", row.id, column.id).into(), &at));
        Line { id: row.id.clone().into(), cells: cells.collect(), presses: !row.on.is_empty() }
    });
    TableSpec {
        name: made.name.clone().into(),
        columns: made.columns.iter().map(column).collect(),
        lines: lines.collect(),
        total: made.totals.iter().zip(&made.columns).map(|(one, column)| cell(one, format!("total:{}", column.id).into(), top)).collect(),
        sort: sort.map(|sort| Sort { column: sort.column.clone().into(), down: sort.down }),
        picks: !made.on_pick.is_empty(),
        tallest: Some(tallest),
        empty: empty.map(|node| {
            let (node, at) = (Rc::clone(node), top.clone());
            let draw: Draw = Rc::new(move |window, cx| draw::node(&node, "empty".into(), &at, window, cx));
            draw
        }),
    }
}

impl Page {
    pub(crate) fn keep_data(&mut self, cx: &mut Context<Self>) {
        let tree = self.tree.clone();
        let mut popped = Vec::new();
        let mut tables = Vec::new();
        let mut timelines = Vec::new();
        if let Some(tree) = &tree {
            walk(tree, &mut |found| match found {
                Found::Table(table) => tables.push(table),
                Found::Timeline(timeline) => timelines.push(timeline),
                found => pop(&found, &mut popped),
            });
        }
        for one in &popped {
            walk(&one.content, &mut |found| match found {
                Found::Table(table) => tables.push(table),
                Found::Timeline(timeline) => timelines.push(timeline),
                _ => {}
            });
        }
        for made in &tables {
            self.keep_table(made, cx);
        }
        for made in &timelines {
            self.keep_timeline(made, cx);
        }
        self.kept.tables.retain(|name, _| tables.iter().any(|made| made.id == *name));
        self.kept.timelines.retain(|name, _| timelines.iter().any(|made| made.id == *name));
    }

    fn keep_table(&mut self, made: &view::Table, cx: &mut Context<Self>) {
        let top = At::top(&self.shared);
        let tallest = self.tallest;
        let empty = made.empty.as_deref().map(|node| Rc::new(node.clone()));
        if let Some(kept) = self.kept.tables.get_mut(&made.id) {
            if kept.made == *made {
                return;
            }
            let sort = made.sort.as_ref().filter(|_| kept.made.sort != made.sort);
            let spec = spec(made, sort, empty.as_ref(), &top, tallest);
            let columns_changed = !same_columns(&kept.made, made);
            if columns_changed || kept.made.on_width != made.on_width {
                kept.resize_gen += 1;
                kept.resizing.clear();
            }
            let wide = widths(made);
            let moved = columns_changed || wide != widths(&kept.made);
            kept.entity.update(cx, |table, cx| {
                table.respec(spec, cx);
                if moved {
                    table.set_widths(wide, cx);
                }
            });
            kept.made = made.clone();
            kept.empty = empty;
            return;
        }
        let given = spec(made, made.sort.as_ref(), empty.as_ref(), &top, tallest);
        let entity = cx.new(|cx| Table::new(given, cx));
        let wide = widths(made);
        if !wide.is_empty() {
            entity.update(cx, |table, cx| table.set_widths(wide, cx));
        }
        let name = made.id.clone();
        let heard = cx.subscribe(&entity, move |page, _, event: &TableEvent, cx| page.hear_table(&name, event, cx));
        let kept = TableKept { entity, empty, made: made.clone(), resize_gen: 0, resizing: HashMap::new(), _heard: heard };
        self.kept.tables.insert(made.id.clone(), kept);
    }

    fn hear_table(&mut self, name: &str, event: &TableEvent, cx: &mut Context<Self>) {
        let top = At::top(&self.shared);
        let Some(kept) = self.kept.tables.get_mut(name) else { return };
        let list = Some(name.to_owned());
        match event {
            TableEvent::Press(id) => {
                if let Some(row) = kept.made.rows.iter().find(|row| row.id == id.as_ref()) {
                    top.tell(&row.on, list, Some(row.id.clone()), None);
                }
            }
            TableEvent::Pick(id) => top.tell(&kept.made.on_pick, list, None, Some(json!([id.as_ref()]))),
            TableEvent::Sort(sort) => {
                let sort = view::Sort::new().with_column(sort.column.to_string()).with_down(sort.down);
                top.tell(&kept.made.on_sort, list, None, serde_json::to_value(sort).ok());
            }
            TableEvent::Width { column, wide } => {
                if kept.made.on_width.is_empty() {
                    return;
                }
                let generation = kept.resize_gen;
                let on_width = kept.made.on_width.clone();
                let resized = view::Resized::new().with_column(column.to_string()).with_wide(*wide);
                let name = name.to_owned();
                let settled = Theme::of(cx).motion.typing;
                let task = cx.spawn(async move |page, cx| {
                    cx.background_executor().timer(settled).await;
                    let _ = page.update(cx, |page, _| {
                        if let Some(kept) = page.kept.tables.get(&name)
                            && kept.resize_gen == generation
                            && kept.made.on_width == on_width
                        {
                            At::top(&page.shared).tell(&on_width, Some(name.clone()), None, serde_json::to_value(resized).ok());
                        }
                    });
                });
                kept.resizing.insert(column.clone(), task);
            }
        }
    }
}
