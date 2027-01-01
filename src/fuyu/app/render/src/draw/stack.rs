use std::time::Duration;

use app_kit::{Dress, Size, moving::{Course, Moving, Pulse}, stack::{Align, Backdrop, Dressed, Fill, Stack}};
use fuyu_view as view;
use fuyu_view::Node;
use gpui::{AnyElement, App, IntoElement, ParentElement, SharedString, Window};

use crate::{at::At, convert, leaving::inside};

const MOST_MOVING: usize = 40;
pub(crate) const ROOT: &str = "root";

fn dressed(made: &view::Stack, stack: Stack, at: &At) -> AnyElement {
    if made.colors.is_none() && made.backdrop.is_none() {
        return stack.into_any_element();
    }
    let is_shared = at.shared.is_shared_place.get();
    let own = |color| convert::own(color, view::Tone::Plain);
    let colors = made.colors.as_deref().copied().unwrap_or_default();
    let dress = Dress {
        accent: colors.accent.map(own),
        base: colors.base.map(own).filter(|_| !is_shared),
        ink: colors.ink.map(own).filter(|_| !is_shared),
    };
    let backdrop = made.backdrop.as_deref().filter(|_| !is_shared).map(|backdrop| Backdrop {
        to: backdrop.to.map(own),
        across: backdrop.across,
        border: backdrop.border.map(own),
        radius: convert::radius(backdrop.radius.unwrap_or(view::Radius::Large)),
        ..Backdrop::new(own(backdrop.color))
    });
    Dressed::new(dress, stack).backdrop(backdrop).grow(made.grow).into_any_element()
}

fn moves(at: &At) -> bool {
    let count = at.shared.moving.get();
    let free = !at.still && at.row.is_none() && count < MOST_MOVING;
    if free {
        at.shared.moving.set(count + 1);
    }
    free
}

pub(crate) fn foot(root: &view::Stack) -> Option<usize> {
    if root.across {
        return None;
    }
    root.children.iter().rposition(|child| matches!(child, Node::Stack(row) if row.foot))
}

fn grows(node: &Node) -> bool {
    match node {
        Node::Stack(made) => made.grow,
        Node::Text(made) => made.grow,
        _ => false,
    }
}

fn staggered(children: Vec<(SharedString, bool, AnyElement)>, motion: &view::Motion, at: &At) -> Vec<AnyElement> {
    let course = convert::course(motion);
    let step = Duration::from_millis(motion.stagger.into());
    children.into_iter().enumerate().map(|(index, (name, grow, child))| {
        if !moves(at) {
            return child;
        }
        let wait = course.wait + step * index as u32;
        Moving::new((gpui::ElementId::from(name), "in"), child).enter(motion.enter.map(convert::pose)).course(Course { wait, ..course }).grow(grow).into_any_element()
    }).collect()
}

fn moved(made: &view::Stack, id: SharedString, stack: AnyElement, at: &At) -> AnyElement {
    let Some(motion) = made.motion.as_deref() else { return stack };
    let enter = motion.enter.filter(|_| motion.stagger == 0).map(convert::pose);
    let pulse = motion.pulse.filter(|_| !at.shared.is_calm.get()).map(|pulse| Pulse { lowest: pulse.lowest, length: Duration::from_millis(pulse.millis.into()) });
    if enter.is_none() && pulse.is_none() || !moves(at) {
        return stack;
    }
    Moving::new((gpui::ElementId::from(id), "moving"), stack).enter(enter).course(convert::course(motion)).pulse(pulse).grow(made.grow).into_any_element()
}

pub(super) fn stack(made: &view::Stack, id: SharedString, at: &At, window: &mut Window, cx: &mut App) -> AnyElement {
    let lifted = if at.row.is_none() && id == ROOT && at.shared.is_foot_lifted.get() { foot(made) } else { None };
    let mut children: Vec<_> = super::names("", &made.children)
        .into_iter()
        .zip(&made.children)
        .enumerate()
        .filter(|(index, (_, child))| !matches!(child, Node::Toast(_)) && Some(*index) != lifted)
        .map(|(index, (name, child))| {
            let below = at.path.as_ref().map(|path| At { path: Some(inside(path, &name)), ..at.clone() });
            let drawn = super::node(child, name.clone(), below.as_ref().unwrap_or(at), window, cx);
            (index, (name, grows(child), drawn))
        })
        .collect();
    if let Some(path) = &at.path {
        let ghosts: Vec<_> = at.shared.ghosts.borrow().iter().filter(|ghost| ghost.path == *path).cloned().collect();
        for ghost in ghosts {
            let gone = At { still: true, path: None, ..at.clone() };
            let drawn = super::node(&ghost.node, ghost.name.clone(), &gone, window, cx);
            let leaving = Moving::new((gpui::ElementId::from(ghost.name.clone()), "out"), drawn).leaving(convert::pose(ghost.to), ghost.since).course(ghost.course);
            let place = children.iter().position(|(index, _)| *index >= ghost.index).unwrap_or(children.len());
            children.insert(place, (ghost.index, (ghost.name, false, leaving.into_any_element())));
        }
    }
    let children: Vec<_> = children.into_iter().map(|(_, child)| child).collect();
    let children = match made.motion.as_deref() {
        Some(motion) if motion.stagger > 0 => staggered(children, motion, at),
        _ => children.into_iter().map(|(_, _, child)| child).collect(),
    };
    let own = id.clone();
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
    moved(made, own, dressed(made, stack, at), at)
}
