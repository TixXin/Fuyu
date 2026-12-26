use app_kit::{Size, stack::{Align, Fill, Stack}};
use fuyu_view as view;
use fuyu_view::Node;
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Window};

use crate::{at::At, convert};

pub(super) fn stack(made: &view::Stack, id: SharedString, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let children: Vec<_> = super::names("", &made.children)
        .into_iter()
        .zip(&made.children)
        .filter(|(_, child)| !matches!(child, Node::Toast(_)))
        .map(|(id, child)| super::node(child, id, at, window, cx))
        .collect();
    let mut stack = Stack::new(id)
        .gap(convert::size(made.gap))
        .align(match made.align {
            view::Align::Stretch => Align::Stretch,
            view::Align::Start => Align::Start,
            view::Align::Center => Align::Center,
            view::Align::End => Align::End,
            view::Align::Between => Align::Between,
            _ => Align::Stretch,
        })
        .fill(match made.fill {
            view::Fill::None => Fill::None,
            view::Fill::Card => Fill::Card,
            view::Fill::Sunken => Fill::Sunken,
            _ => Fill::None,
        })
        .grow(made.grow)
        .wrap(made.wrap)
        .narrow(made.narrow as f32)
        .title(made.title.clone())
        .name(made.name.clone())
        .children(children);
    if made.across {
        stack = stack.across();
    }
    if made.padded {
        stack = stack.padded(Size::L);
    }
    if let Some(open) = made.open {
        stack = stack.open(open);
    }
    if !made.on.is_empty() {
        let (at, on) = (at.clone(), made.on.clone());
        stack = stack.on_press(move |_, _| at.act(&on, None));
    }
    stack.into_any_element()
}
