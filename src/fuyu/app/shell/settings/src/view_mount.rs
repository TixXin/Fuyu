mod entry;
mod host;
#[cfg(test)]
mod tests;

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    rc::{Rc, Weak},
    time::Instant,
};

use app_kit::{Draw, Lang, form::{Control, Form, FormAction, FormSpec, FormTyped, Request, Value}};
use fuyu_api::{BlockKind, Manifest, Point, SettingKind, SettingsBlock, view::{self, Node}};
use gpui::{App, AppContext, Context, ElementId, Entity, EntityId, IntoElement, SharedString, Subscription, Window, WindowId, div};
use serde_json::Value as Json;

use crate::{Entry, spec};

pub use host::{ViewHost, ViewSlot};
use host::Installation;

type Draft = BTreeMap<String, Json>;
type Read<V> = for<'a> fn(&'a V, &Window) -> Option<ViewForm<'a>>;

pub struct ViewForm<'a> {
    form: &'a Entity<Form>,
    entries: &'a [Entry],
    typed: &'a HashMap<SharedString, Value>,
    tables: Option<&'a HashMap<SharedString, Json>>,
}

impl<'a> ViewForm<'a> {
    pub fn new(form: &'a Entity<Form>, entries: &'a [Entry], typed: &'a HashMap<SharedString, Value>) -> Self {
        Self { form, entries, typed, tables: None }
    }

    pub fn with_tables(mut self, tables: &'a HashMap<SharedString, Json>) -> Self {
        self.tables = Some(tables);
        self
    }

    fn preview(&self, entry: &Entry, block: &SettingsBlock) -> Option<Draft> {
        if block.kind != BlockKind::Preview { return None; }
        let mut draft = entry.watching(&block.watch)?;
        for field in &entry.settings {
            if let Some(value) = draft.get_mut(&field.key) {
                let full_key = spec::key(&entry.plugin, &field.key);
                if let Some(typed) = self.typed.get(&full_key)
                    && let Some(now) = spec::stored(field, typed) {
                    *value = now;
                } else if let Some(table) = self.tables.and_then(|tables| tables.get(&full_key)) {
                    value.clone_from(table);
                } else {
                    value.clone_from(entry.draft(field));
                }
            }
        }
        entry.preview_values(block, draft)
    }
}

fn find<'a>(entries: &'a [Entry], key: &str) -> Option<(&'a Entry, &'a SettingsBlock)> {
    let (plugin, name) = spec::parts(key)?;
    let id = name.strip_prefix(spec::BLOCK)?;
    let entry = entries.iter().find(|entry| entry.plugin == plugin && !entry.values.failed && entry.values.running)?;
    let block = entry.values.blocks.iter().find(|block| block.id == id && matches!(block.kind, BlockKind::View | BlockKind::Preview))?;
    Some((entry, block))
}

fn declared(manifest: &Manifest, entry: &Entry, block: &SettingsBlock) -> bool {
    if manifest.id != entry.plugin || manifest.version != entry.values.version
        || !manifest.points.iter().any(|point| point.kind == Point::Settings && point.id == block.view_id) {
        return false;
    }
    let declared = manifest.settings_blocks.iter().find(|one| one.view_id == block.view_id);
    let Some(declared) = declared else {
        return block.kind == BlockKind::View && block.id == block.view_id && block.watch.is_empty();
    };
    declared.id == block.id && declared.kind == block.kind && declared.watch == block.watch
        && block.watch.iter().all(|key| {
            let Some(field) = entry.settings.iter().find(|field| field.key == *key) else { return false };
            field.kind != SettingKind::Password && manifest.settings.iter().any(|now| now.key == *key && now.kind == field.kind)
        })
}

struct Displayed {
    window: WindowId,
    form: EntityId,
    read_at: Option<Instant>,
    installation: Installation,
    block: SettingsBlock,
    version: String,
    revision: u64,
    inputs: u64,
}

impl Displayed {
    fn belongs_to(&self, form: &Entity<Form>, window: &Window, entry: &Entry) -> bool {
        self.form == form.entity_id() && self.window == window.window_handle().window_id()
            && self.read_at == entry.values.read_at && self.version == entry.values.version
            && self.installation.owner == entry.values.read_owner
    }
}

fn inputs(entry: &Entry, block: &SettingsBlock, lang: Lang) -> u64 {
    let mut state = DefaultHasher::new();
    std::mem::discriminant(&lang).hash(&mut state);
    for field in &entry.settings {
        if field.kind != SettingKind::Password && block.watch.contains(&field.key) {
            field.key.hash(&mut state);
            entry.draft(field).hash(&mut state);
            entry.editable(field).hash(&mut state);
        }
    }
    state.finish()
}

#[derive(Default)]
struct Mounts {
    slots: RefCell<HashMap<SharedString, Rc<ViewSlot>>>,
    displayed: RefCell<HashMap<SharedString, Displayed>>,
    host: Option<ViewHost>,
}

impl Mounts {
    fn source(&self, window: &Window, cx: &App) -> Option<ViewHost> {
        self.host.clone().or_else(|| ViewHost::for_window(window.window_handle().window_id(), cx))
    }
}

#[derive(Default)]
pub struct ViewMount {
    mounts: Rc<Mounts>,
    heard: Option<[Subscription; 2]>,
}

impl ViewMount {
    pub fn subscribe<V: 'static>(form: &Entity<Form>, window: &mut Window, cx: &mut Context<V>, read: Read<V>) -> Self {
        let mut mount = Self::default();
        mount.listen(form, window, cx, read, None);
        mount
    }

    pub(crate) fn listen<V: 'static>(
        &mut self, form: &Entity<Form>, window: &mut Window, cx: &mut Context<V>, read: Read<V>, host: Option<ViewHost>,
    ) {
        self.abandon(cx);
        let owner = window.window_handle().window_id();
        self.mounts = Rc::new(Mounts {
            host, displayed: RefCell::new(self.mounts.displayed.take()), slots: RefCell::default(),
        });
        let mounts = self.mounts.clone();
        let load = cx.subscribe_in(form, window, move |this, form, event: &FormAction, window, cx| {
            let FormAction::Load { key, request } = event else { return };
            if window.window_handle().window_id() != owner
                || !spec::parts(key).is_some_and(|(_, name)| name.starts_with(spec::BLOCK))
                || !form.read(cx).current(key, *request) { return; }
            if mounts.slots.borrow().get(key).is_some_and(|slot| slot.active() && slot.form_id() == form.entity_id()
                && slot.window.window_id() == owner && slot.request() == *request) { return; }
            let slot = read(this, window).filter(|now| now.form.entity_id() == form.entity_id())
                .and_then(|now| now.begin(&mounts, key, *request, window, cx));
            let Some(slot) = slot else {
                form.update(cx, |form, cx| form.loaded(key, *request, None, cx));
                return;
            };
            load_view(&slot, &mounts, read, window, cx);
        });
        let mounts = self.mounts.clone();
        let typed = cx.subscribe_in(form, window, move |this, form, event: &FormTyped, window, cx| {
            if window.window_handle().window_id() != owner { return; }
            let Some(now) = read(this, window).filter(|now| now.form.entity_id() == form.entity_id()) else { return };
            let target_key = if event.key.starts_with("record ") {
                let probe = event.value.clone().unwrap_or_else(|| Value::Text(SharedString::default()));
                form.read(cx).cell_edit(&event.key, &probe).map(|(key, _)| key)
            } else {
                Some(event.key.clone())
            };
            let Some(target_key) = target_key else { return };
            let Some((plugin, name)) = spec::parts(&target_key) else { return };
            let Some(entry) = now.entries.iter().find(|entry| entry.plugin == plugin && !entry.values.failed) else { return };
            for (key, block) in entry.plugin_views() {
                if block.kind != BlockKind::Preview || !block.watch.iter().any(|watched| watched == name) { continue; }
                let slot = mounts.slots.borrow().get(&key).cloned();
                if let Some(slot) = slot && slot.form_id() == form.entity_id() && slot.window.window_id() == owner {
                    slot.redraw(cx);
                }
            }
        });
        self.heard = Some([load, typed]);
        if !self.mounts.displayed.borrow().is_empty() {
            form.update(cx, |form, cx| {
                for key in self.mounts.displayed.borrow().keys() { form.retry(key, cx); }
            });
        }
    }

    pub fn respec(
        &mut self, form: &Entity<Form>, mut made: FormSpec, entries: &[Entry], lang: Lang, window: &mut Window, cx: &mut App,
    ) {
        let previous = self.mounts.displayed.take();
        let mut displayed = HashMap::new();
        let mut redraw = Vec::new();
        let mut retry = Vec::new();
        for field in made.sections.iter_mut().flat_map(|s| &mut s.fields) {
            let Control::Embed { revision, .. } = &mut field.control else { continue };
            let Some((entry, block)) = find(entries, &field.key) else {
                if self.active(&field.key) { retry.push(field.key.clone()); }
                continue;
            };
            let current = inputs(entry, block, lang);
            let old = previous.get(&field.key);
            let mut installation = match old.filter(|old| old.belongs_to(form, window, entry)) {
                Some(old) => old.installation.clone(),
                None => Installation::new(&entry.values.read_owner),
            };
            if !installation.bound() && let Some(host) = self.mounts.source(window, cx) {
                installation.bind(&host);
            }
            if let Some(old) = old {
                if old.form == form.entity_id() && old.window == window.window_handle().window_id()
                    && old.block == *block && old.version == entry.values.version
                    && old.installation.same(&installation) {
                    if let Some(slot) = self.mounts.slots.borrow().get(&field.key).filter(|slot| slot.active()) {
                        *revision = old.revision;
                        if old.inputs != current { redraw.push(slot.clone()); }
                    }
                } else {
                    retry.push(field.key.clone());
                }
            }
            displayed.insert(field.key.clone(), Displayed {
                form: form.entity_id(), window: window.window_handle().window_id(), read_at: entry.values.read_at, installation,
                block: block.clone(), version: entry.values.version.clone(), revision: *revision, inputs: current,
            });
        }
        self.mounts.displayed.replace(displayed);
        form.update(cx, |form, cx| {
            for key in retry { form.retry(&key, cx); }
            form.respec(made, window, cx);
        });
        for slot in redraw { slot.redraw(cx); }
    }

    fn active(&self, key: &SharedString) -> bool {
        self.mounts.slots.borrow().get(key).is_some_and(|slot| slot.active())
    }

    pub fn redraw(&self, plugin: &str, view: &str, cx: &mut App) {
        let slots: Vec<_> = self.mounts.slots.borrow().values()
            .filter(|slot| slot.plugin == plugin && slot.surface.id == view).cloned().collect();
        for slot in slots { slot.redraw(cx); }
    }

    pub fn abandon(&self, cx: &mut App) {
        let slots: Vec<_> = self.mounts.slots.borrow().values().cloned().collect();
        for slot in slots { slot.retry(cx); }
    }

    pub fn close(&mut self, cx: &mut App) {
        self.heard = None;
        self.abandon(cx);
        self.mounts = Rc::default();
    }
}

impl ViewForm<'_> {
    fn begin(
        &self, mounts: &Rc<Mounts>, key: &SharedString, request: Request, window: &Window, cx: &mut App,
    ) -> Option<Rc<ViewSlot>> {
        let (entry, block) = find(self.entries, key)?;
        let host = mounts.source(window, cx)?;
        let manifest = {
            let mut displayed = mounts.displayed.borrow_mut();
            let shown = displayed.get_mut(key)?;
            if !shown.belongs_to(self.form, window, entry) || shown.block != *block { return None; }
            shown.installation.bind(&host);
            shown.installation.manifest(&host)?
        };
        if !declared(&manifest, entry, block) { return None; }
        if let Some(slot) = mounts.slots.borrow().get(key).cloned() {
            if !slot.active() || slot.form_id() != self.form.entity_id()
                || slot.window.window_id() != window.window_handle().window_id()
                || !slot.matches(&host, block, &manifest) { return None; }
            slot.render_owner()?;
            slot.replace_request(request);
            return Some(slot);
        }
        let slot = ViewSlot::new(host.clone(), window.window_handle(), self.form, key.clone(), block, &manifest, request);
        slot.owner()?;
        let (weak, saved) = (Rc::downgrade(&slot), Rc::downgrade(mounts));
        let joined = self.form.update(cx, |form, _| form.on_leave(key, request, move || {
            let Some(slot) = weak.upgrade() else { return };
            slot.leave();
            if let Some(mounts) = saved.upgrade() {
                let mut slots = mounts.slots.borrow_mut();
                if slots.get(&slot.key).is_some_and(|now| Rc::ptr_eq(now, &slot)) {
                    slots.remove(&slot.key);
                }
            }
        }));
        if !joined { return None; }
        mounts.slots.borrow_mut().insert(key.clone(), slot.clone());
        host.join(&slot);
        Some(slot)
    }
}

#[derive(Clone)]
struct Load {
    mounts: Weak<Mounts>,
    slot: Weak<ViewSlot>,
    request: Request,
}

impl Load {
    fn new(slot: &Rc<ViewSlot>, mounts: &Rc<Mounts>) -> Self {
        Self { mounts: Rc::downgrade(mounts), slot: Rc::downgrade(slot), request: slot.request() }
    }

    fn current<'a>(
        &self, now: Option<&ViewForm<'a>>, window: &Window, cx: &mut App,
    ) -> Option<(Rc<ViewSlot>, &'a Entry, &'a SettingsBlock)> {
        let slot = self.slot.upgrade()?;
        if !slot.pending(self.request, cx) { return None; }
        let field = self.mounts.upgrade().and_then(|mounts| {
            if slot.window.window_id() != window.window_handle().window_id()
                || !mounts.slots.borrow().get(&slot.key).is_some_and(|live| Rc::ptr_eq(live, &slot)) { return None; }
            let now = now.filter(|now| now.form.entity_id() == slot.form_id())?;
            let (entry, block) = find(now.entries, &slot.key)?;
            let host = mounts.source(window, cx)?;
            let displayed = mounts.displayed.borrow();
            let shown = displayed.get(&slot.key)?;
            let manifest = shown.installation.manifest(&host)?;
            (shown.belongs_to(now.form, window, entry) && shown.block == *block
                && slot.matches(&host, block, &manifest) && declared(&manifest, entry, block)).then_some((entry, block))
        });
        let Some((entry, block)) = field else {
            slot.reject(self.request, cx);
            return None;
        };
        Some((slot, entry, block))
    }

    fn finish(&self, now: Option<ViewForm<'_>>, node: Option<Node>, window: &mut Window, cx: &mut App) {
        let Some((slot, entry, block)) = self.current(now.as_ref(), window, cx) else { return };
        let Some(now) = now else { return };
        let draw = node.and_then(|node| {
            let draft = now.preview(entry, block);
            if !slot.running() { return None; }
            slot.mount(node, draft, window, cx)
        });
        if self.current(Some(&now), window, cx).is_none() { return; }
        let draw = draw.filter(|_| slot.running()).map(|draw| self.while_shown(draw));
        now.form.update(cx, |form, cx| form.loaded(&slot.key, self.request, draw, cx));
    }

    fn while_shown(&self, draw: Draw) -> Draw {
        let load = self.clone();
        Rc::new(move |window, cx| {
            let Some(slot) = load.slot.upgrade().filter(|slot| slot.active()
                && slot.request() == load.request && slot.window.window_id() == window.window_handle().window_id()) else {
                return div().into_any_element();
            };
            let id = ElementId::from(("settings-view", slot.form_id()));
            let marker = window.use_keyed_state((id, slot.key.clone()), cx, |_, cx| {
                cx.on_release(move |last: &mut Option<Load>, cx| {
                    let Some(last) = last.take() else { return };
                    if let Some(slot) = last.slot.upgrade() && slot.request() == last.request { slot.retry(cx); }
                }).detach();
                None
            });
            if !load.mounts.upgrade().and_then(|mounts| mounts.source(window, cx)).is_some_and(|host| slot.hosted_by(&host))
                || slot.render_owner().is_none() {
                marker.update(cx, |last, _| *last = None);
                let stale = load.clone();
                cx.defer(move |cx| {
                    if let Some(slot) = stale.slot.upgrade() { slot.reject(stale.request, cx); }
                });
                return div().into_any_element();
            }
            marker.update(cx, |last, _| *last = Some(load.clone()));
            draw(window, cx)
        })
    }
}

fn load_view<V: 'static>(
    slot: &Rc<ViewSlot>, mounts: &Rc<Mounts>, read: Read<V>, window: &mut Window, cx: &mut Context<V>,
) {
    let load = Load::new(slot, mounts);
    let Some(render) = slot.render() else { return slot.reject(load.request, cx) };
    slot.task.replace(Some(cx.spawn_in(window, async move |this, cx| {
        let ready = this.update_in(cx, |this, window, cx| {
            load.current(read(this, window).as_ref(), window, cx).is_some()
        });
        if !ready.unwrap_or(false) { return; }
        let node = cx.background_spawn(render).await;
        let _ = this.update_in(cx, |this, window, cx| {
            load.finish(read(this, window), node, window, cx);
        });
    })));
}

pub(crate) fn decode(bytes: &[u8]) -> Option<Node> {
    if bytes.len() > view::BYTE_LIMIT { return None; }
    let node = serde_json::from_slice::<Node>(bytes).ok()?;
    view::check(&node).ok()?;
    (!matches!(node, Node::Unknown(_))).then_some(node)
}
