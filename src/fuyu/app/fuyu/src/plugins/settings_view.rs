mod route;
#[cfg(test)]
mod tests;

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet},
    rc::{Rc, Weak},
    sync::{Arc, OnceLock},
};

use app_kernel::{Kernel, News, Status};
use app_kit::{Draw, form::Request};
use app_render::{Event, Page};
use app_shell_settings::{SettingsWindow, view_mount::{ViewHost, ViewSlot}};
use app_system_machine::secrets::Secrets;
use fuyu_api::Point;
use fuyu_view::{Control, Node, Row, Rows};
use gpui::{
    App, AppContext, AsyncApp, Context, Entity, EntityId, FocusHandle, InteractiveElement,
    IntoElement, ParentElement, Styled, Task, Window, WindowId, div,
};
use serde_json::Value;

use super::{bridge::{At, Bridge, Msg}, pictures, placed::decode, refresh::Range};

type Draft = BTreeMap<String, Value>;
type RowJobs = HashMap<(String, u32), Task<()>>;

pub(super) struct Views {
    host: RefCell<Option<ViewHost>>,
    secrets: Arc<OnceLock<Secrets>>,
    secret_windows: RefCell<HashSet<(WindowId, EntityId)>>,
    serial: Cell<u64>,
    blocks: RefCell<HashMap<At, Weak<Block>>>,
    pub(in crate::plugins) cards: RefCell<Vec<super::widget_target::OpenCard>>,
}

struct Block {
    at: At,
    local: At,
    slot: Weak<ViewSlot>,
    request: Cell<Request>,
    page: Entity<Page>,
    focus: FocusHandle,
    draft: RefCell<Option<Draft>>,
    rows: RefCell<RowJobs>,
    _lifetime: Entity<()>,
}

impl Block {
    fn active(&self) -> bool {
        self.slot.upgrade().is_some_and(|slot| slot.active())
    }

    fn current(&self) -> Option<Rc<ViewSlot>> {
        let slot = self.slot.upgrade()?;
        (slot.active() && slot.request() == self.request.get() && slot.running()).then_some(slot)
    }
}

impl Views {
    pub(super) fn new(secrets: Arc<OnceLock<Secrets>>) -> Self {
        Self {
            host: RefCell::default(),
            secrets,
            secret_windows: RefCell::default(),
            serial: Cell::new(0),
            blocks: RefCell::default(),
            cards: RefCell::default(),
        }
    }

    fn host(&self) -> Option<ViewHost> {
        self.host.borrow().clone()
    }

    fn local(&self, local: &At) -> Option<Rc<Block>> {
        self.blocks.borrow().get(local)?.upgrade().filter(|block| block.active())
    }

    fn at(&self, at: &At) -> Vec<Rc<Block>> {
        self.blocks.borrow().values().filter_map(Weak::upgrade)
            .filter(|block| block.at == *at && block.active()).collect()
    }

    fn unique(&self, at: &At) -> Option<Rc<Block>> {
        let mut blocks = self.at(at).into_iter();
        let first = blocks.next()?;
        blocks.next().is_none().then_some(first)
    }

    pub(super) fn page(&self, at: &At) -> Option<Entity<Page>> {
        Some(self.unique(at)?.page.clone())
    }

    fn private_key(&self, at: &At) -> At {
        let serial = self.serial.get() + 1;
        self.serial.set(serial);
        let mut key = at.clone();
        key.surface.instance = Some(serial.to_string());
        key
    }
}

impl Bridge {
    pub fn connect_settings(
        &self,
        kernel: Arc<Kernel>,
        settings: &mut SettingsWindow,
        window: &mut Window,
        cx: &mut Context<SettingsWindow>,
    ) {
        let mut secrets_attached = false;
        let owner = (window.window_handle().window_id(), cx.entity_id());
        if let Some(secrets) = self.settings_views.secrets.get()
            && self.settings_views.secret_windows.borrow_mut().insert(owner)
        {
            let listed = secrets.clone();
            let written = secrets.clone();
            settings.connect_plugin_secrets(
                move |plugin, secret| {
                    listed
                        .list(plugin, None)
                        .map(|names| names.iter().any(|name| name == secret))
                        .map_err(|error| error.message)
                },
                move |plugin, secret, value| {
                    match value {
                        Some(value) => written.set(plugin, secret, value),
                        None => written.remove(plugin, secret),
                    }
                    .map_err(|error| error.message)
                },
                window,
                cx,
            );
            secrets_attached = true;
        }
        let had_host = self.settings_views.host().is_some_and(|host| Arc::ptr_eq(host.kernel(), &kernel));
        settings.connect_view_host(self.settings_host(kernel.clone()), window, cx);
        settings.connect_plugin_options(move |plugin, query| kernel.settings_options(plugin, query), window, cx);
        if secrets_attached && had_host {
            settings.reload(window, cx);
        }
    }

    pub(crate) fn settings_host(&self, kernel: Arc<Kernel>) -> ViewHost {
        if let Some(host) = self.settings_views.host() && Arc::ptr_eq(host.kernel(), &kernel) {
            return host;
        }
        let bridge = self.me.clone();
        let host = ViewHost::new(kernel, move |slot, tree, draft, window, cx| {
            bridge.upgrade()?.mount_settings(slot, tree, draft, window, cx)
        });
        self.settings_views.host.replace(Some(host.clone()));
        host
    }

    pub fn settings_closed(&self, id: WindowId, cx: &mut App) {
        self.settings_views.secret_windows.borrow_mut().retain(|(window, _)| *window != id);
        if let Some(host) = self.settings_views.host() { host.close(id, cx); }
        self.release_inactive(cx);
    }

    fn mount_settings(
        &self,
        slot: &Rc<ViewSlot>,
        mut tree: Node,
        draft: Option<Draft>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Draw> {
        if slot.window.window_id() != window.window_handle().window_id()
            || slot.surface.point != Point::Settings || slot.surface.instance.is_some()
            || !self.settings_views.host().is_some_and(|host| Arc::ptr_eq(host.kernel(), slot.kernel())) {
            return None;
        }
        prepare(&mut tree, draft.as_ref());
        let at = At { plugin: slot.plugin.as_str().into(), surface: slot.surface.clone() };
        let active = Rc::downgrade(slot);
        let block = self.settings_views.at(&at).into_iter().find(|block| block.slot.ptr_eq(&active)).unwrap_or_else(|| {
            let local = self.settings_views.private_key(&at);
            let page = self.page_for(slot.kernel(), &local, None, cx);
            let focus = cx.focus_handle();
            let (weak, key, focused, owner) = (self.me.clone(), local.clone(), focus.clone(), slot.window);
            let lifetime = cx.new(|cx| {
                cx.on_release(move |_, cx| {
                    if let Some(bridge) = weak.upgrade() {
                        bridge.release_settings(&key, cx);
                    }
                    cx.defer(move |cx| {
                        let _ = owner.update(cx, |_, window, cx| {
                            if focused.contains_focused(window, cx) { window.blur(cx); }
                        });
                    });
                }).detach();
            });
            let block = Rc::new(Block {
                at, local: local.clone(), slot: active, request: Cell::new(slot.request()),
                page, focus, draft: RefCell::default(), rows: RefCell::default(), _lifetime: lifetime,
            });
            self.settings_views.blocks.borrow_mut().insert(local, Rc::downgrade(&block));
            block
        });
        block.request.set(slot.request());
        block.draft.replace(draft);
        block.rows.borrow_mut().clear();
        self.refresh.borrow_mut().change(&block.local, None);
        self.pictures.renew(&block.local, None, cx);
        self.shown.borrow_mut().extend([block.at.clone(), block.local.clone()]);
        block.page.update(cx, |page, cx| page.set(tree, window, cx));
        self.bind(&block.local, &block.page, cx);
        Some(Rc::new(move |_, cx| {
            div().relative().w_full().min_w_0().track_focus(&block.focus)
                .child(block.page.clone()).children(block.page.read(cx).toasts()).into_any_element()
        }))
    }

    fn release_inactive(&self, cx: &mut App) {
        let gone: Vec<_> = self.settings_views.blocks.borrow().iter()
            .filter(|(_, block)| block.upgrade().is_none_or(|block| !block.active()))
            .map(|(key, _)| key.clone()).collect();
        for key in gone { self.release_settings(&key, cx); }
    }

    fn release_settings(&self, local: &At, cx: &mut App) {
        let Some(block) = self.settings_views.blocks.borrow_mut().remove(local) else { return };
        if let Some(block) = block.upgrade() {
            block.rows.borrow_mut().clear();
        }
        self.shown.borrow_mut().remove(local);
        let mut at = local.clone();
        at.surface.instance = None;
        if self.settings_views.at(&at).is_empty() {
            self.shown.borrow_mut().remove(&at);
        }
        self.refresh.borrow_mut().cancel(local);
        self.pictures.forget(local, cx);
        self.unbind(local, cx);
    }
}

fn prepare_rows(rows: &mut [Row], draft: Option<&Draft>) {
    for row in rows {
        for node in row.lead.iter_mut().chain(&mut row.extra) {
            prepare(node, draft);
        }
        for node in row.meta.iter_mut().chain(&mut row.trail).chain(&mut row.children) {
            prepare(node, draft);
        }
    }
}

fn prepare(node: &mut Node, draft: Option<&Draft>) {
    match node {
        Node::Input(input) => {
            input.autofocus = false;
            for child in input.before.iter_mut().chain(&mut input.after) {
                prepare(child, draft);
            }
        }
        Node::Textarea(area) => area.autofocus = false,
        Node::Stack(stack) => {
            for child in &mut stack.children { prepare(child, draft); }
        }
        Node::List(list) => {
            prepare_rows(&mut list.rows, draft);
            if let Some(empty) = &mut list.empty { prepare(empty, draft); }
        }
        Node::Table(table) => {
            for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells).chain(&mut table.totals) {
                if let Some(child) = &mut cell.node { prepare(child, draft); }
            }
            if let Some(empty) = &mut table.empty { prepare(empty, draft); }
        }
        Node::Timeline(timeline) => {
            for moment in &mut timeline.moments {
                for child in moment.meta.iter_mut().chain(&mut moment.inside) { prepare(child, draft); }
            }
            if let Some(empty) = &mut timeline.empty { prepare(empty, draft); }
        }
        Node::Popover(popover) => {
            prepare(&mut popover.trigger, draft);
            prepare(&mut popover.content, draft);
        }
        Node::Preview(preview) => prepare(&mut preview.content, draft),
        Node::Form(form) => {
            let Some(draft) = draft else { return };
            for field in form.sections.iter_mut().flat_map(|section| &mut section.rows) {
                if let Control::Status { text, .. } = &mut field.control
                    && let Some(Value::String(value)) = draft.get(&field.key) {
                    text.clone_from(value);
                }
            }
        }
        _ => {}
    }
}
