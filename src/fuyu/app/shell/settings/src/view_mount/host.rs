use std::{
    cell::{Cell, RefCell},
    collections::HashSet,
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::{Kernel, Status};
use app_kit::{Draw, form::{Form, Request}};
use fuyu_api::{Manifest, Surface, view::Node};
use gpui::{AnyWindowHandle, App, Entity, EntityId, Global, SharedString, Task, WeakEntity, Window, WindowId};

use super::Draft;

type Mount = dyn Fn(&Rc<ViewSlot>, Node, Option<Draft>, &mut Window, &mut App) -> Option<Draw>;

struct Provider(Box<dyn Fn(WindowId) -> Option<ViewHost>>);

impl Global for Provider {}

#[derive(Clone)]
pub struct ViewHost(Rc<Host>);

struct Host {
    kernel: Arc<Kernel>,
    mount: Box<Mount>,
    slots: RefCell<Vec<Weak<ViewSlot>>>,
    seen: RefCell<HashSet<(String, Surface)>>,
}

pub struct ViewSlot {
    host: ViewHost,
    pub window: AnyWindowHandle,
    form: WeakEntity<Form>,
    pub key: SharedString,
    pub plugin: String,
    pub surface: Surface,
    manifest: std::sync::Weak<Manifest>,
    pub(super) task: RefCell<Option<Task<()>>>,
    pub(super) request: Cell<Request>,
    active: Cell<bool>,
    editable: Cell<bool>,
}

impl ViewHost {
    pub fn new(
        kernel: Arc<Kernel>,
        mount: impl Fn(&Rc<ViewSlot>, Node, Option<Draft>, &mut Window, &mut App) -> Option<Draw> + 'static,
    ) -> Self {
        Self(Rc::new(Host { kernel, mount: Box::new(mount), slots: RefCell::default(), seen: RefCell::default() }))
    }

    pub fn provide(cx: &mut App, get: impl Fn(WindowId) -> Option<Self> + 'static) {
        cx.set_global(Provider(Box::new(get)));
    }

    pub(super) fn for_window(id: WindowId, cx: &App) -> Option<Self> {
        let Provider(get) = cx.try_global::<Provider>()?;
        get(id)
    }

    pub fn kernel(&self) -> &Arc<Kernel> {
        &self.0.kernel
    }

    fn slots(&self) -> Vec<Rc<ViewSlot>> {
        self.0.slots.borrow().iter().filter_map(Weak::upgrade).filter(|slot| slot.active.get()).collect()
    }

    pub(super) fn join(&self, slot: &Rc<ViewSlot>) {
        let mut first = true;
        for other in self.slots() {
            if other.plugin == slot.plugin && other.surface == slot.surface {
                first = false;
                other.editable.set(false);
            }
        }
        slot.editable.set(self.0.seen.borrow_mut().insert((slot.plugin.clone(), slot.surface.clone())));
        self.0.slots.borrow_mut().push(Rc::downgrade(slot));
        slot.active.set(true);
        if first {
            self.kernel().visible(&slot.plugin, slot.surface.clone(), true);
        }
    }

    pub fn changed(&self, plugin: &str, surface: &Surface, cx: &mut App) {
        for slot in self.slots() {
            if slot.plugin == plugin && slot.surface == *surface {
                slot.redraw(cx);
            }
        }
    }

    pub fn forget(&self, plugin: &str, cx: &mut App) {
        for slot in self.slots() {
            if slot.plugin == plugin { slot.retry(cx); }
        }
    }

    pub fn prune(&self, cx: &mut App) {
        let slots = self.slots();
        if slots.is_empty() { return; }
        let plugins = self.kernel().plugins();
        for slot in slots {
            if !plugins.iter().any(|plugin| *plugin.id == *slot.plugin
                && matches!(plugin.status, Status::Running | Status::Idle | Status::Starting)
                && plugin.manifest.as_ref().is_some_and(|manifest| slot.belongs_to(manifest))) {
                slot.retry(cx);
            }
        }
    }

    pub fn close(&self, id: WindowId, cx: &mut App) {
        for slot in self.slots() {
            if slot.window.window_id() == id { slot.retry(cx); }
        }
    }
}

impl ViewSlot {
    pub(super) fn new(
        host: ViewHost, window: AnyWindowHandle, form: &Entity<Form>, key: SharedString,
        surface: Surface, manifest: &Arc<Manifest>, request: Request,
    ) -> Rc<Self> {
        Rc::new(Self {
            host, window, form: form.downgrade(), key, plugin: manifest.id.clone(), surface,
            manifest: Arc::downgrade(manifest), task: RefCell::default(), request: Cell::new(request),
            active: Cell::new(false), editable: Cell::new(false),
        })
    }

    pub fn request(&self) -> Request {
        self.request.get()
    }

    pub(super) fn form_id(&self) -> EntityId {
        self.form.entity_id()
    }

    pub fn active(&self) -> bool {
        self.active.get() && self.form.upgrade().is_some()
    }

    pub fn accepts_edit(&self) -> bool {
        self.editable.get() && self.active()
    }

    pub fn kernel(&self) -> &Arc<Kernel> {
        self.host.kernel()
    }

    pub fn running(&self) -> bool {
        self.kernel().plugins().iter().any(|plugin| *plugin.id == *self.plugin
            && matches!(plugin.status, Status::Running)
            && plugin.manifest.as_ref().is_some_and(|manifest| self.belongs_to(manifest)))
    }

    fn belongs_to(&self, manifest: &Arc<Manifest>) -> bool {
        self.manifest.ptr_eq(&Arc::downgrade(manifest))
    }

    pub(super) fn matches(&self, host: &ViewHost, surface: &Surface, manifest: &Arc<Manifest>) -> bool {
        Rc::ptr_eq(&self.host.0, &host.0) && self.surface == *surface && self.belongs_to(manifest)
    }

    pub(super) fn mount(self: &Rc<Self>, tree: Node, draft: Option<Draft>, window: &mut Window, cx: &mut App) -> Option<Draw> {
        (self.host.0.mount)(self, tree, draft, window, cx)
    }

    pub fn redraw(&self, cx: &mut App) {
        if self.active() {
            let _ = self.form.update(cx, |form, cx| form.redraw(&self.key, cx));
        }
    }

    pub(super) fn retry(&self, cx: &mut App) {
        if self.active.get() {
            let _ = self.form.update(cx, |form, cx| form.retry(&self.key, cx));
            self.leave();
        }
    }

    pub(super) fn leave(&self) {
        if !self.active.replace(false) { return; }
        self.task.take();
        self.host.0.slots.borrow_mut().retain(|slot| slot.strong_count() != 0 && !std::ptr::eq(slot.as_ptr(), self));
        if !self.host.slots().iter().any(|other| other.plugin == self.plugin && other.surface == self.surface) {
            self.kernel().visible(&self.plugin, self.surface.clone(), false);
        }
    }
}

impl Drop for ViewSlot {
    fn drop(&mut self) {
        self.leave();
    }
}
