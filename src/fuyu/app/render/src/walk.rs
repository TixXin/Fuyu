use std::rc::Rc;

use fuyu_view::{Amount, Control, Figure, Form, Input, List, Moment, Node, Playhead, Popover, Row, Sound, Table, Textarea, Timeline, Toast, Viewer};

#[derive(Clone, Copy)]
pub(crate) struct Cell<'a> {
    pub table: &'a str,
    pub row: Option<&'a str>,
    pub column: Option<&'a str>,
    pub direct: bool,
}

pub(crate) enum Found<'a> {
    Menu,
    Input(&'a Input),
    Form(&'a Form, Vec<&'a str>),
    Slider(&'a fuyu_view::Slider, Vec<&'a str>, Option<Cell<'a>>),
    List(&'a List),
    Table(&'a Table),
    Timeline(&'a Timeline),
    Chat(&'a fuyu_view::Chat),
    Channel(&'a str),
    Popover(&'a Popover),
    Toast(&'a Toast),
    Textarea(&'a Textarea),
    Viewer(&'a Viewer),
}

pub(crate) fn walk<'a>(node: &'a Node, found: &mut impl FnMut(Found<'a>)) {
    visit(node, &mut Vec::new(), None, false, found);
}

pub(crate) fn walk_empty<'a>(node: &'a Node, table: Option<&'a str>, found: &mut impl FnMut(Found<'a>)) {
    let cell = table.map(|table| Cell { table, row: None, column: None, direct: matches!(node, Node::Slider(_)) });
    visit(node, &mut Vec::new(), cell, false, found);
}

fn visit<'a>(node: &'a Node, keys: &mut Vec<&'a str>, cell: Option<Cell<'a>>, still: bool, found: &mut impl FnMut(Found<'a>)) {
    match node {
        Node::Stack(stack) => {
            let depth = keys.len();
            if !stack.key.is_empty() {
                keys.push(&stack.key);
            }
            stack.children.iter().for_each(|child| visit(child, keys, cell, still, found));
            keys.truncate(depth);
        }
        Node::Menu(_) if !still => found(Found::Menu),
        Node::Input(input) => found(Found::Input(input)),
        Node::Form(form) => {
            for field in form.sections.iter().flat_map(|section| &section.rows) {
                if let Control::Slider { bind, .. } = &field.control
                    && !bind.is_empty()
                {
                    found(Found::Channel(bind));
                }
            }
            if !still {
                found(Found::Form(form, keys.clone()));
            }
        }
        Node::List(list) => found(Found::List(list)),
        Node::Table(table) => {
            found(Found::Table(table));
            let rows = table.rows.iter().map(|row| (Some(row.id.as_str()), &row.cells));
            for (row, cells) in rows.chain([(None, &table.totals)]) {
                for (index, item) in cells.iter().enumerate() {
                    let Some(node) = item.node.as_deref() else { continue };
                    let cell = table.columns.get(index).map(|column| Cell {
                        table: &table.id, row, column: Some(&column.id), direct: matches!(node, Node::Slider(_)),
                    });
                    visit(node, keys, cell, still || cell.is_none(), found);
                }
            }
        }
        Node::Chat(chat) => found(Found::Chat(chat)),
        Node::Timeline(timeline) => found(Found::Timeline(timeline)),
        Node::Preview(preview) => visit(&preview.content, keys, cell, true, found),
        Node::Waveform(wave) => {
            if let Sound::Live(channel) = &wave.sound {
                found(Found::Channel(channel));
            }
        }
        Node::TimedText(timed) => {
            if let Playhead::Live(channel) = &timed.playhead {
                found(Found::Channel(channel));
            }
        }
        Node::Popover(popover) => {
            visit(&popover.trigger, keys, cell, still, found);
            found(Found::Popover(popover));
        }
        Node::Toast(toast) => found(Found::Toast(toast)),
        Node::Textarea(area) => found(Found::Textarea(area)),
        Node::Viewer(viewer) => found(Found::Viewer(viewer)),
        Node::Slider(slider) => {
            if !slider.bind.is_empty() {
                found(Found::Channel(&slider.bind));
            }
            if !still {
                found(Found::Slider(slider, keys.clone(), cell));
            }
        }
        Node::Metric(metric) => figure(&metric.value, found),
        Node::Progress(progress) => {
            if let Amount::Live(channel) = &progress.amount {
                found(Found::Channel(channel));
            }
            if let Some(center) = &progress.center {
                figure(center, found);
            }
        }
        _ => {}
    }
}

fn figure<'a>(figure: &'a Figure, found: &mut impl FnMut(Found<'a>)) {
    if let Figure::Live(channel) = figure {
        found(Found::Channel(channel));
    }
}

pub(crate) struct Popped {
    pub of: usize,
    pub input_slot: Option<(String, bool)>,
    pub content: Rc<Node>,
}

fn copy(of: usize, input_slot: Option<(String, bool)>, node: &Node, out: &mut Vec<Popped>) {
    let content = Rc::new(node.clone());
    walk(&content, &mut |found| pop(&found, out));
    out.push(Popped { of, input_slot, content });
}

pub(crate) fn pop(found: &Found, out: &mut Vec<Popped>) {
    match found {
        Found::Popover(popover) => copy(std::ptr::from_ref(*popover).addr(), None, &popover.content, out),
        Found::Input(input) => {
            for (after, node) in [(false, &input.before), (true, &input.after)] {
                if let Some(node) = node {
                    copy(std::ptr::from_ref(node.as_ref()).addr(), Some((input.key.clone(), after)), node, out);
                }
            }
        }
        _ => {}
    }
}

pub(crate) fn walk_row<'a>(row: &'a Row, found: &mut impl FnMut(Found<'a>)) {
    let slots = [row.lead.as_deref(), row.extra.as_deref()];
    slots.into_iter().flatten().chain(&row.meta).chain(&row.trail).chain(&row.below).chain(&row.children).for_each(|node| walk(node, found));
}

pub(crate) fn walk_moment<'a>(moment: &'a Moment, found: &mut impl FnMut(Found<'a>)) {
    moment.meta.iter().chain(&moment.inside).for_each(|node| walk(node, found));
}

pub(crate) fn stateful(row: &Row) -> bool {
    let mut any = false;
    walk_row(row, &mut |_| any = true);
    any
}
