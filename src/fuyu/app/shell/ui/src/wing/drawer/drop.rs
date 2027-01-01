use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyWindowHandle, App, Bounds, Context, DispatchPhase, Div, DragMoveEvent, ExternalPaths,
    FileDropEvent, InteractiveElement, IntoElement, MouseButton, MouseUpEvent, ParentElement,
    Pixels, Point, Stateful, Styled, WeakEntity, Window, canvas, px,
};

use super::{Drawer, SideWing};
use crate::wing::Target;

#[derive(Clone, PartialEq)]
struct Destination {
    window: AnyWindowHandle,
    opening: usize,
    visit: u64,
    page: Target,
}

struct Movement {
    position: Point<Pixels>,
    destination: Option<Destination>,
}

#[derive(Default)]
pub(super) struct Files {
    last: Rc<Cell<Option<Movement>>>,
    painted: Rc<Cell<bool>>,
}

impl Files {
    pub(super) fn clear(&mut self) {
        if let Some(mut last) = self.last.take() {
            last.destination = None;
            self.last.set(Some(last));
        }
        self.painted.set(false);
    }

    pub(super) fn begin_frame(&mut self) {
        if !self.painted.replace(false) {
            self.clear();
        }
        self.painted = Rc::default();
    }

    pub(super) fn frame(&self, wing: &SideWing, window: &Window, waiting: bool) -> Frame {
        let destination = wing.file_target().filter(|_| !waiting).map(|page| Destination {
            window: window.window_handle(),
            opening: wing.openings,
            visit: wing.file_visit,
            page,
        });
        Frame {
            destination,
            last: self.last.clone(),
            painted: self.painted.clone(),
            bounds: Rc::default(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Frame {
    destination: Option<Destination>,
    last: Rc<Cell<Option<Movement>>>,
    painted: Rc<Cell<bool>>,
    bounds: Rc<Cell<Option<Bounds<Pixels>>>>,
}

impl Frame {
    pub(super) fn measure(&self, body: Div) -> Div {
        let bounds = self.bounds.clone();
        body.on_children_prepainted(move |children, _, _| bounds.set(children.first().copied()))
    }

    pub(super) fn finish(&self, arriving: Option<WeakEntity<SideWing>>) -> impl IntoElement + use<> {
        let (painted, bounds) = (self.painted.clone(), self.bounds.clone());
        canvas(
            |_, _, _| (),
            move |body, (), window, cx| {
                let clip = body.intersect(&window.content_mask().bounds)
                    .intersect(&window.fully_visible_bounds());
                let visible = if let Some(wing) = arriving {
                    wing.upgrade().is_some_and(|wing| wing.read(cx).arrival.is_none())
                } else if let Some(page) = bounds.take() {
                    let part = clip.intersect(&page);
                    part.size.width > px(0.0) && part.size.height > px(0.0)
                } else {
                    false
                };
                painted.set(visible && clip.size.width > px(0.0) && clip.size.height > px(0.0));
            },
        )
        .absolute()
        .inset_0()
        .size_full()
    }

    fn current(&self, wing: &SideWing, window: &Window) -> bool {
        let Some(to) = &self.destination else { return false };
        self.painted.get()
            && window.is_visible()
            && window.window_handle() == to.window
            && wing.drawer.window() == Some(to.window)
            && wing.openings == to.opening
            && wing.file_visit == to.visit
            && wing.arrival.is_none()
            && wing.drawer.placing.is_none()
            && wing.ground.is_some()
            && wing.file_target().as_ref() == Some(&to.page)
    }

    fn hits(wing: &SideWing, window: &Window, position: Point<Pixels>) -> bool {
        let at = (f64::from(f32::from(position.x)), f64::from(f32::from(position.y)));
        wing.pieces.is_some_and(|pieces| pieces.drawer.contains(at))
            && window.fully_visible_bounds().contains(&position)
    }

    fn moved(&self, drawer: &Drawer, position: Point<Pixels>, window: &Window, cx: &App) {
        let last = self.last.take();
        let eligible = last.is_none_or(|last| {
            last.position != position || last.destination == self.destination
        });
        let destination = self.destination.as_ref().filter(|to| {
            let Some(entity) = drawer.wing.upgrade() else { return false };
            let wing = entity.read(cx);
            eligible && self.current(wing, window) && Self::hits(wing, window, position)
                && wing.host.takes_files(&to.page.key, cx)
        });
        self.last.set(Some(Movement { position, destination: destination.cloned() }));
    }

    pub(super) fn listen(self, whole: Stateful<Div>, cx: &mut Context<Drawer>) -> Stateful<Div> {
        let moving = self.clone();
        let released = Rc::new(Cell::new(None::<Movement>));
        let slot = released.clone();
        let last = self.last.clone();
        let cleanup = canvas(
            |_, _, _| (),
            move |_, (), window, _| {
                let cancelled = last.clone();
                window.on_mouse_event(move |_: &FileDropEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        cancelled.take();
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, _, _| {
                    if phase == DispatchPhase::Capture {
                        slot.set(last.take().filter(|_| event.button == MouseButton::Left));
                    }
                });
            },
        ).absolute();
        whole.child(cleanup)
            .on_drag_move(cx.listener(move |drawer, event: &DragMoveEvent<ExternalPaths>, window, cx| {
                moving.moved(drawer, event.event.position, window, cx);
            }))
            .on_drop(cx.listener(move |drawer, paths: &ExternalPaths, window, cx| {
                let Some(last) = released.take() else { return };
                if last.destination.is_none() || last.destination != self.destination {
                    return;
                }
                drawer.ask(cx, |wing, cx| {
                    if self.current(wing, window)
                        && Self::hits(wing, window, last.position)
                        && Self::hits(wing, window, window.mouse_position())
                    {
                        wing.files_dropped(paths.paths().to_vec(), cx);
                    }
                });
            }))
    }
}
