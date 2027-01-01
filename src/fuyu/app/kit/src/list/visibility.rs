use std::{cell::Cell, rc::Rc};

use gpui::{
    AnyElement, AnyWindowHandle, App, Bounds, Context, Element, ElementId, EntityId, EventEmitter,
    GlobalElementId, InspectorElementId, IntoElement, LayoutId, ListOffset, ListState, Pixels,
    Size, Styled, Subscription, WeakEntity, Window, canvas,
};

use super::{List, rows::{Held, PAGE}};
use crate::theme;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TailVisibility {
    Empty,
    Unknown,
    Missing,
    Clipped,
    Whole,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TailSnapshot {
    pub generation: u64,
    pub visibility: TailVisibility,
    pub bounds: Option<Bounds<Pixels>>,
    pub visible: Option<Bounds<Pixels>>,
}

#[derive(Clone, Copy, Debug)]
pub struct TailChanged {
    pub window: AnyWindowHandle,
}

impl EventEmitter<TailChanged> for List {}

impl List {
    pub fn tail_visibility(&self, window: &Window) -> TailSnapshot {
        self.tail.read(window, &self.state, self.source())
    }

    pub fn box_height(&self) -> Pixels {
        self.state.viewport_bounds().size.height
    }

    pub fn set_tallest(&mut self, tallest: f32, cx: &mut Context<Self>) {
        if self.spec.tallest.replace(tallest) != Some(tallest) {
            cx.notify();
        }
    }
}

impl TailView for List {
    fn watch(&mut self) -> &mut Watch {
        &mut self.tail
    }

    fn source(&self) -> Source {
        if self.rest.rows.is_some() || self.fed.as_ref().is_some_and(|fed| fed.waiting) {
            return Source::Waiting;
        }
        self.tail.source(&self.held)
    }
}

pub(crate) trait TailView: EventEmitter<TailChanged> + Sized + 'static {
    fn watch(&mut self) -> &mut Watch;
    fn source(&self) -> Source;
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Source {
    Empty,
    Waiting,
    Missing,
    Ready(usize),
}

#[derive(Default)]
pub(crate) struct Watch {
    generation: u64,
    revision: u64,
    at: Option<usize>,
    delivered: bool,
    painted: Option<Painted>,
    last: Option<(AnyWindowHandle, u64, TailVisibility)>,
}

struct Mount {
    _visibility: Subscription,
}

struct Painted {
    revision: u64,
    mount: WeakEntity<Mount>,
    window: AnyWindowHandle,
    viewport: Size<Pixels>,
    safe: Bounds<Pixels>,
    scale: f32,
    offset: ListOffset,
    source: Source,
    item: Option<ItemBounds>,
}

#[derive(Clone, Copy)]
struct ItemBounds {
    bounds: Bounds<Pixels>,
    clip: Bounds<Pixels>,
}

impl ItemBounds {
    fn whole(self) -> bool {
        !self.bounds.is_empty()
            && self.bounds.left() >= self.clip.left()
            && self.bounds.top() >= self.clip.top()
            && self.bounds.right() <= self.clip.right()
            && self.bounds.bottom() <= self.clip.bottom()
    }
}

impl Watch {
    pub(crate) fn new(total: usize) -> Self {
        Self { at: total.checked_sub(1), ..Self::default() }
    }

    pub(crate) fn restart(&mut self, total: usize) {
        self.generation = self.generation.wrapping_add(1);
        self.at = total.checked_sub(1);
        self.delivered = false;
        self.invalidate();
    }

    pub(super) fn postponed(&mut self, cx: &mut Context<List>) {
        if let Some(frame) = &self.painted {
            self.publish(frame.window, TailVisibility::Unknown, cx);
        }
    }

    pub(crate) fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn received(&mut self, from: usize, count: usize) {
        if count == 0 {
            self.failed(from);
        } else {
            if self.at.is_some_and(|at| (from..from.saturating_add(count)).contains(&at)) {
                self.delivered = true;
            }
            self.invalidate();
        }
    }

    pub(crate) fn failed(&mut self, from: usize) {
        if self.at.is_some_and(|at| from <= at && from / PAGE == at / PAGE) {
            self.delivered = false;
            self.invalidate();
        }
    }

    pub(crate) fn source(&self, held: &Held) -> Source {
        match self.at {
            None => Source::Empty,
            Some(at) if !self.delivered || held.current(at).is_none() => Source::Missing,
            Some(at) => Source::Ready(at),
        }
    }

    pub(crate) fn read(&self, window: &Window, state: &ListState, source: Source) -> TailSnapshot {
        let mut result = TailSnapshot {
            generation: self.generation,
            visibility: TailVisibility::Unknown,
            bounds: None,
            visible: None,
        };
        let Some(frame) = &self.painted else { return result };
        if frame.revision != self.revision || frame.window != window.window_handle() || !frame.mount.is_upgradable()
            || !window.is_visible() || frame.viewport != window.viewport_size()
            || frame.safe != window.fully_visible_bounds() || frame.scale != window.scale_factor()
            || frame.offset != state.logical_scroll_top() || frame.source != source
        {
            return result;
        }
        result.visibility = match source {
            Source::Empty => TailVisibility::Empty,
            Source::Waiting => TailVisibility::Unknown,
            Source::Missing => TailVisibility::Missing,
            Source::Ready(_) => match frame.item {
                None => TailVisibility::Clipped,
                Some(item) => {
                    result.bounds = Some(item.bounds);
                    if item.whole() {
                        result.visible = Some(item.bounds);
                        TailVisibility::Whole
                    } else {
                        result.visible = Some(item.bounds.intersect(&item.clip));
                        TailVisibility::Clipped
                    }
                }
            },
        };
        result
    }

    fn publish<V: TailView>(&mut self, window: AnyWindowHandle, status: TailVisibility, cx: &mut Context<V>) {
        let key = (window, self.generation, status);
        if self.last.replace(key) != Some(key) {
            cx.emit(TailChanged { window });
        }
    }

    fn gone<V: TailView>(&mut self, mount: EntityId, cx: &mut Context<V>) {
        if let Some(frame) = &self.painted
            && frame.mount.entity_id() == mount
        {
            let window = frame.window;
            self.painted = None;
            self.invalidate();
            self.publish(window, TailVisibility::Unknown, cx);
        }
    }

    pub(crate) fn sample<V: TailView>(&self, source: Source, state: &ListState, cx: &Context<V>) -> (Sample, impl IntoElement + use<V>) {
        let sample = Sample { source, item: Rc::default() };
        let item = sample.item.clone();
        let owner = cx.weak_entity();
        let revision = self.revision;
        let state = state.clone();
        let placed = state.clone();
        let finish = canvas(move |_, _, _| placed.logical_scroll_top(), move |_, offset, window, cx| {
            if !theme::lively(cx) || !window.is_visible() {
                return;
            }
            let mount = window.use_keyed_state(("tail", owner.entity_id()), cx, |window, cx| {
                let id = cx.entity_id();
                let released = owner.clone();
                cx.on_release(move |_, cx| {
                    let _ = released.update(cx, |view, cx| view.watch().gone(id, cx));
                }).detach();
                let owner = owner.clone();
                let visibility = window.observe_window_visibility(move |_, _, cx| {
                    let _ = owner.update(cx, |view, cx| view.watch().gone(id, cx));
                });
                Mount { _visibility: visibility }
            });
            let _ = owner.update(cx, |view, cx| {
                let current = view.source();
                let watch = view.watch();
                if watch.revision != revision || current != source {
                    return;
                }
                watch.painted = Some(Painted {
                    revision,
                    mount: mount.downgrade(),
                    window: window.window_handle(),
                    viewport: window.viewport_size(),
                    safe: window.fully_visible_bounds(),
                    scale: window.scale_factor(),
                    offset,
                    source,
                    item: item.take(),
                });
                let status = watch.read(window, &state, current).visibility;
                watch.publish(window.window_handle(), status, cx);
            });
        }).absolute().size_0();
        (sample, finish)
    }
}

pub(crate) struct Sample {
    source: Source,
    item: Rc<Cell<Option<ItemBounds>>>,
}

impl Sample {
    pub(crate) fn mark(&self, at: usize, child: AnyElement) -> AnyElement {
        if self.source == Source::Ready(at) {
            Last { child, item: self.item.clone() }.into_any_element()
        } else {
            child
        }
    }
}

struct Last {
    child: AnyElement,
    item: Rc<Cell<Option<ItemBounds>>>,
}

impl Element for Last {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, window: &mut Window, cx: &mut App) -> (LayoutId, ()) {
        (self.child.request_layout(window, cx), ())
    }

    fn prepaint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.prepaint(window, cx);
    }

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, bounds: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
        let clip = window.content_mask().bounds.intersect(&window.fully_visible_bounds()).intersect(&theme::area(window, cx));
        self.item.set(Some(ItemBounds { bounds, clip }));
    }
}
