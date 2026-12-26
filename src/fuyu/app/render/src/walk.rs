use std::rc::Rc;

use fuyu_view::{Amount, Control, Figure, Form, Input, List, Moment, Node, Playhead, Popover, Row, Sound, Table, Textarea, Timeline, Toast, Viewer};

pub(crate) enum Found<'a> {
    Input(&'a Input),
    Form(&'a Form),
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
    match node {
        Node::Stack(stack) => stack.children.iter().for_each(|child| walk(child, found)),
        Node::Input(input) => found(Found::Input(input)),
        Node::Form(form) => {
            for field in form.sections.iter().flat_map(|section| &section.rows) {
                if let Control::Slider { bind, .. } = &field.control
                    && !bind.is_empty()
                {
                    found(Found::Channel(bind));
                }
            }
            found(Found::Form(form));
        }
        Node::List(list) => found(Found::List(list)),
        Node::Table(table) => {
            found(Found::Table(table));
            let cells = table.rows.iter().flat_map(|row| &row.cells).chain(&table.totals);
            cells.filter_map(|cell| cell.node.as_deref()).for_each(|node| walk(node, found));
        }
        Node::Chat(chat) => found(Found::Chat(chat)),
        Node::Timeline(timeline) => found(Found::Timeline(timeline)),
        Node::Preview(preview) => walk(&preview.content, found),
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
            walk(&popover.trigger, found);
            found(Found::Popover(popover));
        }
        Node::Toast(toast) => found(Found::Toast(toast)),
        Node::Textarea(area) => found(Found::Textarea(area)),
        Node::Viewer(viewer) => found(Found::Viewer(viewer)),
        Node::Slider(slider) if !slider.bind.is_empty() => found(Found::Channel(&slider.bind)),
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
    pub content: Rc<Node>,
}

fn copy(of: usize, node: &Node, out: &mut Vec<Popped>) {
    let content = Rc::new(node.clone());
    walk(&content, &mut |found| pop(&found, out));
    out.push(Popped { of, content });
}

pub(crate) fn pop(found: &Found, out: &mut Vec<Popped>) {
    match found {
        Found::Popover(popover) => copy(std::ptr::from_ref(*popover).addr(), &popover.content, out),
        Found::Input(input) => {
            for node in [&input.before, &input.after].into_iter().flatten() {
                copy(std::ptr::from_ref(node.as_ref()).addr(), node, out);
            }
        }
        _ => {}
    }
}

pub(crate) fn walk_row<'a>(row: &'a Row, found: &mut impl FnMut(Found<'a>)) {
    let slots = [row.lead.as_deref(), row.extra.as_deref()];
    slots.into_iter().flatten().chain(&row.meta).chain(&row.trail).chain(&row.children).for_each(|node| walk(node, found));
}

pub(crate) fn walk_moment<'a>(moment: &'a Moment, found: &mut impl FnMut(Found<'a>)) {
    moment.meta.iter().chain(&moment.inside).for_each(|node| walk(node, found));
}

pub(crate) fn stateful(row: &Row) -> bool {
    let mut any = false;
    walk_row(row, &mut |_| any = true);
    any
}
