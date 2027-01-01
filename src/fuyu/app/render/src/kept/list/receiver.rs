use std::{cell::OnceCell, ops::Deref, path::PathBuf, rc::{Rc, Weak}};

use app_kit::list::ListDone;
use fuyu_view::Action;
use gpui::{
    AnyElement, App, Bounds, Element, ElementId, Entity, EventEmitter, GlobalElementId,
    InspectorElementId, IntoElement, LayoutId, Pixels, Render, SharedString, Subscription, Window,
};
use serde_json::Value as Json;

use super::{ListKept, Shown};
use crate::at::{At, Shared};

pub(super) struct Receiver {
    action: Action,
    name: SharedString,
    shared: Weak<Shared>,
    first_revision: Option<u64>,
    without_row: OnceCell<Subscription>,
}

impl Receiver {
    fn send(&self, row: Option<String>, paths: &[PathBuf]) {
        let Some(shared) = self.shared.upgrade() else { return };
        let paths = paths.iter().map(|path| Json::String(path.to_string_lossy().into_owned())).collect();
        At::top(&shared).tell(&self.action, Some(self.name.to_string()), row, Some(Json::Array(paths)));
    }
}

impl ListKept {
    pub(super) fn receive(&mut self, name: &SharedString, action: &Action, shared: &Rc<Shared>) {
        let next = (self.ways.takes && !action.is_empty()).then_some(action);
        if self.receiver.as_ref().map(|receiver| &receiver.action) == next {
            return;
        }
        self.receiver = next.map(|action| Rc::new(Receiver {
            action: action.clone(),
            name: name.clone(),
            shared: Rc::downgrade(shared),
            first_revision: self.ways.file_target_revision,
            without_row: OnceCell::new(),
        }));
        let receiver = self.receiver.as_ref().map(Rc::downgrade).unwrap_or_default();
        match &mut self.entity {
            Shown::List(list) => list.receiver = receiver,
            Shown::Grid(grid) => grid.receiver = receiver,
        }
    }

    pub(super) fn dropped_on(&self, id: &SharedString, revision: u64, paths: &[PathBuf]) {
        let Some(receiver) = &self.receiver else { return };
        if let (Some(first), Some(last)) = (receiver.first_revision, self.ways.file_target_revision)
            && (first..=last).contains(&revision)
        {
            receiver.send(self.file_target(id, revision), paths);
        }
    }
}

pub(crate) struct Target<T: 'static> {
    pub(super) entity: Entity<T>,
    receiver: Weak<Receiver>,
}

impl<T> Clone for Target<T> {
    fn clone(&self) -> Self {
        Self { entity: self.entity.clone(), receiver: self.receiver.clone() }
    }
}

impl<T> Deref for Target<T> {
    type Target = Entity<T>;

    fn deref(&self) -> &Self::Target {
        &self.entity
    }
}

impl<T: Render + EventEmitter<ListDone>> Target<T> {
    pub(super) fn new(entity: Entity<T>) -> Self {
        Self { entity, receiver: Weak::new() }
    }

    pub(super) fn element(&self) -> AnyElement {
        let child = self.entity.clone().into_any_element();
        if self.receiver.upgrade().is_some_and(|receiver| receiver.without_row.get().is_none()) {
            FirstPaint { child, target: self.clone() }.into_any_element()
        } else {
            child
        }
    }
}

struct FirstPaint<T: 'static> {
    child: AnyElement,
    target: Target<T>,
}

impl<T: EventEmitter<ListDone> + 'static> Element for FirstPaint<T> {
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

    fn paint(&mut self, _: Option<&GlobalElementId>, _: Option<&InspectorElementId>, _: Bounds<Pixels>, _: &mut (), _: &mut (), window: &mut Window, cx: &mut App) {
        self.child.paint(window, cx);
        let Some(receiver) = self.target.receiver.upgrade() else { return };
        receiver.without_row.get_or_init(|| {
            let owner = Rc::downgrade(&receiver);
            cx.subscribe(&self.target.entity, move |_, event: &ListDone, _| {
                if let ListDone::Files(paths) = event
                    && let Some(receiver) = owner.upgrade()
                {
                    receiver.send(None, paths);
                }
            })
        });
    }
}
