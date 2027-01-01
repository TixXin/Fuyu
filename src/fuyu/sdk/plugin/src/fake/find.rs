use fuyu_view::{Button, Input, Node, Row, Slider, Textarea, Toggle};

pub(super) enum Found<'a> {
    Button(&'a Button, Option<(&'a str, &'a str)>),
    Row(&'a str, &'a Row),
    Toggle(&'a Toggle),
    Slider(&'a Slider),
    Input(&'a Input, Option<(&'a str, &'a str)>),
    Textarea(&'a Textarea, Option<(&'a str, &'a str)>),
    Other(&'a Node),
}

pub(super) fn walk<'a>(node: &'a Node, row: Option<(&'a str, &'a str)>, see: &mut dyn FnMut(Found<'a>)) {
    match node {
        Node::Stack(stack) => {
            see(Found::Other(node));
            stack.children.iter().for_each(|child| walk(child, row, see));
        }
        Node::Button(button) => see(Found::Button(button, row)),
        Node::Toggle(toggle) => see(Found::Toggle(toggle)),
        Node::Slider(slider) => see(Found::Slider(slider)),
        Node::Input(input) => {
            see(Found::Input(input, row));
            input.before.iter().chain(input.after.iter()).for_each(|child| walk(child, row, see));
        }
        Node::Textarea(area) => see(Found::Textarea(area, row)),
        Node::Empty(empty) => {
            see(Found::Other(node));
            if let Some(button) = &empty.action {
                see(Found::Button(button, row));
            }
        }
        Node::List(list) => {
            see(Found::Other(node));
            list.rows.iter().for_each(|item| walk_row(&list.id, item, see));
            if list.total == 0 {
                list.empty.iter().for_each(|child| walk(child, row, see));
            }
        }
        Node::Table(table) => {
            see(Found::Other(node));
            for line in &table.rows {
                let at = Some((table.id.as_str(), line.id.as_str()));
                line.cells.iter().filter_map(|cell| cell.node.as_deref()).for_each(|child| walk(child, at, see));
            }
            table.totals.iter().filter_map(|cell| cell.node.as_deref()).for_each(|child| walk(child, row, see));
            if table.rows.is_empty() {
                table.empty.iter().for_each(|child| walk(child, row, see));
            }
        }
        Node::Timeline(timeline) => {
            see(Found::Other(node));
            for moment in &timeline.moments {
                let at = Some((timeline.id.as_str(), moment.id.as_str()));
                moment.meta.iter().chain(&moment.inside).for_each(|child| walk(child, at, see));
                moment.buttons.iter().for_each(|button| see(Found::Button(button, at)));
            }
            if timeline.moments.is_empty() {
                timeline.empty.iter().for_each(|child| walk(child, row, see));
            }
        }
        Node::Popover(popover) => {
            walk(&popover.trigger, row, see);
            walk(&popover.content, row, see);
        }
        _ => see(Found::Other(node)),
    }
}

pub(super) fn walk_row<'a>(list: &'a str, row: &'a Row, see: &mut dyn FnMut(Found<'a>)) {
    see(Found::Row(list, row));
    let at = Some((list, row.id.as_str()));
    let blocks = row.lead.iter().chain(row.extra.iter()).map(Box::as_ref);
    blocks.chain(&row.meta).chain(&row.trail).chain(&row.below).chain(&row.children).for_each(|child| walk(child, at, see));
    row.buttons.iter().for_each(|button| see(Found::Button(button, at)));
}
