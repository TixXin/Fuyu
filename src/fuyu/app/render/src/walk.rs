use fuyu_view::{Amount, Control, Figure, Form, Input, List, Node, Row};

pub(crate) enum Found<'a> {
    Input(&'a Input),
    Form(&'a Form),
    List(&'a List),
    Channel(&'a str),
}

pub(crate) fn walk<'a>(node: &'a Node, found: &mut impl FnMut(Found<'a>)) {
    match node {
        Node::Stack(stack) => stack.children.iter().for_each(|child| walk(child, found)),
        Node::Input(input) => {
            found(Found::Input(input));
            [&input.before, &input.after].into_iter().flatten().for_each(|child| walk(child, found));
        }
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

pub(crate) fn walk_row<'a>(row: &'a Row, found: &mut impl FnMut(Found<'a>)) {
    let slots = [row.lead.as_deref(), row.extra.as_deref()];
    slots.into_iter().flatten().chain(&row.meta).chain(&row.trail).chain(&row.children).for_each(|node| walk(node, found));
}

pub(crate) fn stateful(row: &Row) -> bool {
    let mut any = false;
    walk_row(row, &mut |_| any = true);
    any
}
