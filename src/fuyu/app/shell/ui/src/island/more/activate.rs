use std::{cell::{Cell, RefCell}, collections::HashMap, rc::Rc};

use app_shell_core::place::{Edge, Notch, Rect, StageAlign};
use gpui::{
    Bounds, Context, EntityId, ListOffset, Pixels, Point, SharedString, Styled, Window, canvas,
};

use super::{Cursor, Drawn, Island, Layout, More, Press};
use crate::island::trail::Slot;

#[derive(PartialEq)]
struct Surface {
    bounds: Bounds<Pixels>,
    visible: Bounds<Pixels>,
    card: Option<Bounds<Pixels>>,
    scale: f32,
    area: Rect,
    align: StageAlign,
    edge: Option<Edge>,
    notch: Option<Notch>,
    layout: Layout,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Visibility {
    Stale,
    Clipped,
    Whole,
}

#[derive(Default)]
pub(super) struct Display {
    surface: Option<Surface>,
    pub(super) offset: Cell<ListOffset>,
    frame: u64,
    nodes: RefCell<HashMap<usize, Rc<Node>>>,
}

pub(super) struct Node {
    pub(super) id: SharedString,
    at: usize,
    target: Drawn,
    painted: Cell<Option<(u64, Bounds<Pixels>)>>,
}

impl Display {
    pub(super) fn node(&self, owner: EntityId, at: usize, target: &Drawn) -> Rc<Node> {
        let mut nodes = self.nodes.borrow_mut();
        if let Some(node) = nodes.get(&at)
            && node.target == *target
        {
            return node.clone();
        }
        let node = Rc::new(Node {
            id: format!("more-{owner}-{}-{at}", self.frame).into(),
            at,
            target: target.clone(),
            painted: Cell::new(None),
        });
        nodes.insert(at, node.clone());
        node
    }

    pub(super) fn mark(&self, node: Rc<Node>) -> impl gpui::IntoElement + use<> {
        let frame = self.frame;
        canvas(|_, _, _| (), move |_, _, window, _| {
            node.painted.set(Some((frame, window.content_mask().bounds)));
        }).absolute().size_0()
    }

    pub(super) fn invalidate(&mut self) {
        self.surface = None;
    }
}

impl More {
    pub(super) fn owns_list(&self, island: &Island) -> bool {
        island.peek.item_spots.borrow().input.more.ptr_eq(&Rc::downgrade(&self.rows))
    }

    fn surface(&self, island: &Island, window: &Window) -> Surface {
        Surface {
            bounds: window.bounds(),
            visible: window.fully_visible_bounds(),
            card: island.outline_drawn(),
            scale: window.scale_factor(),
            area: island.put.window(),
            align: island.put.stage().align,
            edge: island.put.stage().attached_edge,
            notch: island.lines.notch(),
            layout: self.layout,
        }
    }

    pub(super) fn begin_frame(&self, cursor: &mut Cursor, island: &Island, window: &Window) {
        let surface = self.surface(island, window);
        if cursor.display.surface.as_ref() != Some(&surface)
            || cursor.display.offset.get() != self.scroll.logical_scroll_top()
        {
            cursor.pressed = None;
            cursor.display.nodes.get_mut().clear();
            cursor.display.surface = Some(surface);
        }
        cursor.display.frame += 1;
    }

    pub(super) fn visibility(
        &self,
        cursor: &Cursor,
        requested: Option<&Node>,
        island: &Island,
        window: &Window,
    ) -> Visibility {
        let (at, target) = requested.map_or((cursor.at, &cursor.current), |node| (node.at, &node.target));
        if !self.owns_list(island) || !island.accepts_more(window) || !island.settings.shows_more
            || self.rows.target(at) != Some(target)
            || island.more_entry(at).is_none_or(|entry| {
                island.trail_routes().drawn(entry, Slot::More(at)) != *target
            })
        {
            return Visibility::Stale;
        }
        let missing = if requested.is_some() { Visibility::Stale } else { Visibility::Clipped };
        let surface = self.surface(island, window);
        let display = &cursor.display;
        if cursor.scrolled || display.surface.as_ref() != Some(&surface)
            || display.offset.get() != self.scroll.logical_scroll_top()
        {
            return missing;
        }
        let nodes = display.nodes.borrow();
        let Some(node) = nodes.get(&at) else { return missing };
        if requested.is_some_and(|old| old.id != node.id) || node.target != *target {
            return Visibility::Stale;
        }
        let Some((frame, mask)) = node.painted.get() else { return missing };
        if frame != display.frame {
            return missing;
        }
        let Some(card) = surface.card else { return missing };
        let Some(row) = self.scroll.bounds_for_item(at) else { return missing };
        let view = self.scroll.viewport_bounds().intersect(&mask)
            .intersect(&card).intersect(&surface.visible);
        if self.layout.view >= self.layout.row
            && window.pixel_snap(row.top()) >= window.pixel_snap(view.top())
            && window.pixel_snap(row.bottom()) <= window.pixel_snap(view.bottom())
            && window.pixel_snap(row.left()) >= window.pixel_snap(view.left())
            && window.pixel_snap(row.right()) <= window.pixel_snap(view.right())
            && window.pixel_snap(row.size.height) >= self.layout.row
            && row.size.width > Pixels::ZERO
        {
            Visibility::Whole
        } else {
            Visibility::Clipped
        }
    }

    pub(super) fn reveal(&self, cursor: &mut Cursor) {
        cursor.pressed = None;
        cursor.display.frame += 1;
        if self.layout.view >= self.layout.row {
            self.scroll.scroll_to_reveal_item(cursor.at);
        }
    }

    pub(super) fn activate_row(
        &self,
        island: &mut Island,
        node: &Node,
        mouse: Option<Point<Pixels>>,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        let Some(cursor) = &self.cursor else { return };
        match self.visibility(cursor.read(cx), Some(node), island, window) {
            Visibility::Stale => {}
            Visibility::Clipped => {
                if !island.current_trail(&node.target, window, cx) {
                    return;
                }
                island.cancel_trail();
                cursor.update(cx, |cursor, _| {
                    cursor.at = node.at;
                    cursor.current = node.target.clone();
                    self.reveal(cursor);
                });
                cx.notify();
            }
            Visibility::Whole if mouse.is_some() => {
                cursor.update(cx, |cursor, _| {
                    cursor.at = node.at;
                    cursor.current = node.target.clone();
                    cursor.pressed = Some(Press::Mouse);
                });
                island.hold_trail(&node.target, Press::Mouse, mouse, window, cx);
            }
            Visibility::Whole => {
                cursor.update(cx, |cursor, _| cursor.pressed = None);
                island.cancel_trail();
                island.trail_pressed(&node.target, window, cx);
            }
        }
    }

    pub(super) fn finish(
        &self,
        island: &mut Island,
        press: Press,
        mouse: Option<(&Node, Point<Pixels>)>,
        window: &mut Window,
        cx: &mut Context<Island>,
    ) {
        let Some(cursor) = &self.cursor else { return };
        if !self.owns_list(island) {
            return;
        }
        let target = cursor.update(cx, |cursor, _| {
            let matches = match mouse {
                Some((node, _)) => cursor.at == node.at && cursor.current == node.target,
                None => cursor.focus.is_focused(window),
            };
            (cursor.pressed.take() == Some(press)
                && matches
                && self.visibility(cursor, mouse.map(|(node, _)| node), island, window) == Visibility::Whole)
                .then(|| cursor.current.clone())
        });
        if let Some(target) = target {
            island.release_trail(&target, press, mouse.map(|(_, pos)| pos), window, cx);
        } else {
            island.cancel_trail();
        }
    }
}
