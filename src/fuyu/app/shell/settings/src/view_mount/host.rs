use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::{Kernel, PluginRecord, PluginState, Status};
use app_kit::{Draw, form::{Form, Request}};
use fuyu_api::{Frame, Manifest, Point, SettingsBlock, Surface, view::Node};
use gpui::{AnyWindowHandle, App, Entity, EntityId, Global, SharedString, Task, WeakEntity, Window, WindowId};

use super::{Draft, decode};
use crate::store::ReadOwner;

type Mount = dyn Fn(&Rc<ViewSlot>, Node, Option<Draft>, &mut Window, &mut App) -> Option<Draw>;

struct Provider(Box<dyn Fn(WindowId) -> Option<ViewHost>>);

impl Global for Provider {}

#[derive(Clone)]
pub struct ViewHost(Rc<Host>);

struct Host {
    kernel: Arc<Kernel>,
    mount: Box<Mount>,
    slots: RefCell<Vec<Weak<ViewSlot>>>,
    editors: RefCell<HashMap<(String, Surface), WindowId>>,
}

#[derive(Clone)]
pub(super) struct Installation {
    host: Option<Weak<Host>>,
    pub(super) owner: ReadOwner,
}

impl Installation {
    pub(super) fn new(owner: &ReadOwner) -> Self {
        Self { host: None, owner: owner.clone() }
    }

    pub(super) fn bound(&self) -> bool {
        self.host.is_some()
    }

    pub(super) fn bind(&mut self, host: &ViewHost) {
        self.host.get_or_insert_with(|| Rc::downgrade(&host.0));
    }

    pub(super) fn same(&self, other: &Self) -> bool {
        self.owner == other.owner && match (&self.host, &other.host) {
            (Some(a), Some(b)) => a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        }
    }

    pub(super) fn manifest(&self, host: &ViewHost) -> Option<Arc<Manifest>> {
        if !self.host.as_ref()?.ptr_eq(&Rc::downgrade(&host.0)) { return None; }
        self.owner.upgrade()
    }
}

fn available(state: &PluginState) -> bool {
    state.saved_on() && !state.paused && !state.runtime_blocked && !state.update_pending
        && matches!(state.status, Some(Status::Running | Status::Idle | Status::Starting))
}

fn checked(state: &PluginState, manifest: &Arc<Manifest>) -> bool {
    available(state) && state.runtime == manifest.runtime
        && state.version.as_deref() == Some(manifest.version.as_str()) && state.matches_manifest(manifest) == Some(true)
}

pub struct ViewSlot {
    host: ViewHost,
    pub window: AnyWindowHandle,
    form: WeakEntity<Form>,
    pub key: SharedString,
    pub plugin: String,
    pub surface: Surface,
    block: SettingsBlock,
    manifest: std::sync::Weak<Manifest>,
    pub(super) task: RefCell<Option<Task<()>>>,
    request: Cell<Request>,
    dispatch: Cell<Option<Arc<()>>>,
    active: Cell<bool>,
    editable: Cell<bool>,
}

impl ViewHost {
    pub fn new(
        kernel: Arc<Kernel>,
        mount: impl Fn(&Rc<ViewSlot>, Node, Option<Draft>, &mut Window, &mut App) -> Option<Draw> + 'static,
    ) -> Self {
        Self(Rc::new(Host { kernel, mount: Box::new(mount), slots: RefCell::default(), editors: RefCell::default() }))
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
        let window = slot.window.window_id();
        let editor = *self.0.editors.borrow_mut().entry((slot.plugin.clone(), slot.surface.clone())).or_insert(window);
        for other in self.slots() {
            if other.plugin == slot.plugin && other.surface == slot.surface {
                if other.manifest.ptr_eq(&slot.manifest) { first = false; }
                if editor == window { other.editable.set(false); }
            }
        }
        slot.editable.set(editor == window);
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
            if slot.plugin == plugin && slot.render_owner().is_none() { slot.reject(slot.request(), cx); }
        }
    }

    pub fn prune(&self, cx: &mut App) {
        let slots = self.slots();
        if slots.is_empty() { return; }
        let states = self.kernel().plugin_states();
        for slot in slots {
            if !matches!(states.get(&slot.plugin), Some(PluginRecord::Installed(state))
                if slot.manifest.upgrade().is_some_and(|manifest| checked(state, &manifest))) {
                slot.reject(slot.request(), cx);
            }
        }
    }

    pub fn close(&self, id: WindowId, cx: &mut App) {
        for slot in self.slots() {
            if slot.window.window_id() == id { slot.retry(cx); }
        }
        self.0.editors.borrow_mut().retain(|_, owner| *owner != id);
    }
}

impl ViewSlot {
    pub(super) fn new(
        host: ViewHost, window: AnyWindowHandle, form: &Entity<Form>, key: SharedString,
        block: &SettingsBlock, manifest: &Arc<Manifest>, request: Request,
    ) -> Rc<Self> {
        Rc::new(Self {
            host, window, form: form.downgrade(), key, plugin: manifest.id.clone(),
            surface: Surface::new(Point::Settings, block.view_id.clone()), block: block.clone(),
            manifest: Arc::downgrade(manifest), task: RefCell::default(), request: Cell::new(request),
            dispatch: Cell::default(),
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

    pub(super) fn owner(&self) -> Option<PluginState> {
        let manifest = self.manifest.upgrade()?;
        let PluginRecord::Installed(state) = self.kernel().plugin_states().remove(&self.plugin)? else { return None };
        checked(&state, &manifest).then_some(state)
    }

    pub fn render_owner(&self) -> Option<PluginState> {
        if !self.active() { return None; }
        self.owner()
    }

    pub fn running(&self) -> bool {
        self.render_owner().is_some_and(|state| matches!(state.status, Some(Status::Running)))
    }

    pub(super) fn hosted_by(&self, host: &ViewHost) -> bool {
        Rc::ptr_eq(&self.host.0, &host.0)
    }

    pub(super) fn matches(&self, host: &ViewHost, block: &SettingsBlock, manifest: &Arc<Manifest>) -> bool {
        self.hosted_by(host) && self.block == *block && self.manifest.ptr_eq(&Arc::downgrade(manifest))
    }

    pub(super) fn replace_request(&self, request: Request) {
        self.dispatch.take();
        self.task.take();
        self.request.set(request);
    }

    pub(super) fn render(&self) -> Option<impl Future<Output = Option<Node>> + Send + 'static + use<>> {
        let owner = self.render_owner()?;
        let request = self.request();
        let frame = Frame::new(request.width, request.height, request.dark);
        let render = self.kernel().render_for(&self.plugin, &owner, self.surface.clone(), frame);
        let kernel = self.kernel().downgrade();
        let plugin = self.plugin.clone();
        let ticket = Arc::new(());
        let pending = Arc::downgrade(&ticket);
        self.dispatch.set(Some(ticket));
        Some(async move {
            let PluginRecord::Installed(now) = kernel.upgrade()?.plugin_states().remove(&plugin)? else { return None };
            if !available(&now) || owner.same_package(&now) != Some(true) || pending.upgrade().is_none() { return None; }
            decode(&render.await.ok()?)
        })
    }

    pub(super) fn pending(&self, request: Request, cx: &App) -> bool {
        self.active.get() && self.request() == request
            && self.form.upgrade().is_some_and(|form| form.read(cx).current(&self.key, request))
    }

    pub fn showing(&self, request: Request, cx: &App) -> bool {
        self.active.get() && self.request() == request
            && self.form.upgrade().is_some_and(|form| form.read(cx).showing(&self.key, request))
    }

    pub(super) fn reject(&self, request: Request, cx: &mut App) {
        if self.active.get() && self.request() == request
            && self.form.update(cx, |form, cx| form.loaded(&self.key, request, None, cx)).is_err() {
            self.leave();
        }
    }

    pub(super) fn mount(self: &Rc<Self>, tree: Node, draft: Option<Draft>, window: &mut Window, cx: &mut App) -> Option<Draw> {
        (self.host.0.mount)(self, tree, draft, window, cx)
    }

    pub fn redraw(&self, cx: &mut App) {
        if self.active() {
            self.dispatch.take();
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
        self.dispatch.take();
        self.task.take();
        self.host.0.slots.borrow_mut().retain(|slot| slot.strong_count() != 0 && !std::ptr::eq(slot.as_ptr(), self));
        let remaining: Vec<_> = self.host.slots().into_iter()
            .filter(|other| other.plugin == self.plugin && other.surface == self.surface)
            .collect();
        let pair = (self.plugin.clone(), self.surface.clone());
        let mut editors = self.host.0.editors.borrow_mut();
        if editors.get(&pair).copied() == Some(self.window.window_id()) {
            let next = remaining.iter().rev().find(|other| other.window.window_id() == self.window.window_id())
                .or_else(|| remaining.last());
            if let Some(next) = next {
                let target_window = next.window.window_id();
                editors.insert(pair, target_window);
                if !remaining.iter().any(|other| other.window.window_id() == target_window && other.editable.get()) {
                    next.editable.set(true);
                }
            } else {
                editors.remove(&pair);
            }
        }
        drop(editors);
        if !remaining.iter().any(|other| self.manifest.ptr_eq(&other.manifest) || other.render_owner().is_some())
            && self.owner().is_some()
        {
            self.kernel().visible(&self.plugin, self.surface.clone(), false);
        }
    }
}

impl Drop for ViewSlot {
    fn drop(&mut self) {
        self.leave();
    }
}
