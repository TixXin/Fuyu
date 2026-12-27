use std::rc::Rc;

use app_kit::popover::{How, Popover};
use fuyu_view as view;
use fuyu_view::Node;
use gpui::{AnyElement, App, IntoElement, SharedString, Window};

use crate::at::At;

pub(super) fn popover(made: &view::Popover, id: SharedString, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let Some(content) = at.shared.drawn.borrow().popovers.get(&std::ptr::from_ref(made).addr()).cloned() else {
        return super::blank();
    };
    let within = at.clone();
    let inside = move |window: &mut Window, cx: &mut App| {
        let content: Rc<Node> = Rc::clone(&content);
        super::node(&content, "content".into(), &within, window, cx)
    };
    let mut popover = match made.trigger.as_ref() {
        Node::Button(button) => Popover::button(id, super::button(button, "trigger".into(), at), inside),
        trigger => Popover::new(id, super::node(trigger, "trigger".into(), at, window, cx), inside),
    }
    .name(made.name.clone())
    .how(match made.how {
        view::OpenOn::Click => How::Click,
        view::OpenOn::Hover => How::Hover,
        view::OpenOn::Hold => How::Hold,
        _ => How::Click,
    });
    if made.centred {
        popover = popover.in_the_middle();
    }
    if made.width > 0 {
        popover = popover.width(made.width as f32);
    }
    popover.into_any_element()
}
