mod canvas;
mod control;
mod data;
mod id;
mod menu;
mod popover;
mod remote;
mod show;
mod sprite;
mod stack;
pub(crate) mod words;

use fuyu_view::Node;
use gpui::{AnyElement, App, IntoElement, SharedString, Window, div};

use crate::at::At;

pub(crate) use control::button;
pub(crate) use id::{button_names, names};
pub(crate) use menu::{enabled as menu_item, spec as menu_spec};
pub(crate) use remote::remote_loader;
pub(crate) use stack::{ROOT, foot};

fn blank() -> AnyElement {
    div().into_any_element()
}

pub(crate) fn node(node: &Node, id: SharedString, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let cell = menu::cell(node, &id, at);
    let at = cell.as_ref().unwrap_or(at);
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
        Node::List(made) if at.row.is_none() => at.shared.drawn.borrow().lists.get(&made.id).map_or_else(blank, |list| list.element()),
        Node::List(_) => blank(),
        Node::Image(made) => show::image(made, id, at),
        Node::Menu(made) => menu::button(made, id, at),
        Node::Popover(made) => popover::popover(made, id, at, window, cx),
        Node::Toast(_) => blank(),
        Node::Textarea(made) => at.shared.drawn.borrow().areas.get(&made.key).map_or_else(blank, |area| area.clone().into_any_element()),
        Node::Viewer(made) => show::viewer(made, at),
        Node::Code(made) => words::code(made, id),
        Node::Diff(made) => words::diff(made, id),
        Node::Markdown(made) => words::markdown(made, id, at),
        Node::Table(made) => at.shared.drawn.borrow().tables.get(&made.id).map_or_else(blank, |table| table.clone().into_any_element()),
        Node::Timeline(made) => at.shared.drawn.borrow().timelines.get(&made.id).map_or_else(blank, |timeline| timeline.clone().into_any_element()),
        Node::Calendar(made) => data::calendar(made, id, at),
        Node::Chat(made) => show::chat(made, at),
        Node::Canvas(made) => canvas::canvas(made, id, at),
        Node::Sprite(made) => sprite::sprite(made, id, at),
        Node::Chart(made) => data::chart(made, id, at),
        Node::Waveform(made) => data::waveform(made, id, at),
        Node::TimedText(made) => data::timed_text(made, id, at, window, cx),
        Node::Preview(made) => data::preview(made, id, at),
        _ => blank(),
    }
}
