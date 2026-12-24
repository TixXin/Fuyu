mod control;
mod id;
mod show;
mod stack;

use fuyu_view::Node;
use gpui::{AnyElement, App, IntoElement, SharedString, Window, div};

use crate::at::At;

pub(crate) use control::{button, slider_of};
pub(crate) use id::{button_names, names};

fn blank() -> AnyElement {
    div().into_any_element()
}

pub(crate) fn node(node: &Node, id: SharedString, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    match node {
        Node::Stack(made) => stack::stack(made, id, at, window, cx),
        Node::Text(made) => show::text(made, id, at),
        Node::TimeText(made) => show::time_text(made, id),
        Node::Icon(made) => show::icon(made, id, at),
        Node::Badge(made) => show::badge(made),
        Node::Empty(made) => show::empty(made, id, at),
        Node::Metric(made) => show::metric(made, id, at),
        Node::Progress(made) => show::progress(made, id, at, cx),
        Node::Button(made) => button(made, id, at).into_any_element(),
        Node::Toggle(made) => control::toggle(made, id, at),
        Node::Choice(made) => control::choice(made, id, at),
        Node::Select(made) => control::select(made, id, at),
        Node::Slider(made) => control::slider(made, id, at),
        Node::Tabs(made) => control::tabs(made, id, at, cx),
        Node::Input(made) => at.shared.drawn.borrow().inputs.get(&made.key).map_or_else(blank, |input| input.clone().into_any_element()),
        Node::Form(made) => at.shared.drawn.borrow().forms.get(&std::ptr::from_ref(made).addr()).map_or_else(blank, |form| form.clone().into_any_element()),
        Node::List(made) if at.row.is_none() => at.shared.drawn.borrow().lists.get(&made.id).map_or_else(blank, |list| list.clone().into_any_element()),
        Node::List(_) => blank(),
    }
}
