mod host;

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    rc::{Rc, Weak},
};

use app_kernel::Status;
use app_kit::{Draw, Lang, form::{Control, Form, FormAction, FormSpec, FormTyped, Request, Value}};
use fuyu_api::{BlockKind, Frame, Manifest, Point, SettingKind, SettingsBlock, Surface, view::{self, Node}};
use gpui::{App, AppContext, Context, ElementId, Entity, IntoElement, SharedString, Subscription, Window, div};
use serde_json::Value as Json;

use crate::{Entry, spec};

pub use host::{ViewHost, ViewSlot};

type Draft = BTreeMap<String, Json>;
type Slots = Rc<RefCell<HashMap<SharedString, Rc<ViewSlot>>>>;
type Read<V> = for<'a> fn(&'a V, &Window) -> Option<ViewForm<'a>>;

pub struct ViewForm<'a> {
    form: &'a Entity<Form>,
    entries: &'a [Entry],
    typed: &'a HashMap<SharedString, Value>,
}

impl<'a> ViewForm<'a> {
    pub fn new(form: &'a Entity<Form>, entries: &'a [Entry], typed: &'a HashMap<SharedString, Value>) -> Self {
        Self { form, entries, typed }
    }

    fn preview(&self, entry: &Entry, block: &SettingsBlock) -> Option<Draft> {
        if block.kind != BlockKind::Preview { return None; }
        let mut draft = entry.watching(&block.watch)?;
        for field in &entry.settings {
            if let Some(value) = draft.get_mut(&field.key) {
                if let Some(typed) = self.typed.get(&spec::key(&entry.plugin, &field.key))
                    && let Some(now) = spec::stored(field, typed) {
                    *value = now;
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
    block: SettingsBlock,
    version: String,
    revision: u64,
    inputs: u64,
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
pub struct ViewMount {
    slots: Slots,
    displayed: HashMap<SharedString, Displayed>,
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
        let slots = self.slots.clone();
        let load = cx.subscribe_in(form, window, move |this, form, event: &FormAction, window, cx| {
            let FormAction::Load { key, request } = event else { return };
            if window.window_handle().window_id() != owner
                || !spec::parts(key).is_some_and(|(_, name)| name.starts_with(spec::BLOCK))
                || !form.read(cx).current(key, *request) { return; }
            let Some(now) = read(this, window).filter(|now| now.form.entity_id() == form.entity_id()) else {
                form.update(cx, |form, cx| form.retry(key, cx));
                return;
            };
            let host = host.clone().or_else(|| ViewHost::for_window(owner, cx));
            let slot = host.and_then(|host| now.begin(&slots, host, key, *request, window, cx));
            let Some(slot) = slot else {
                form.update(cx, |form, cx| form.loaded(key, *request, None, cx));
                return;
            };
            load_view(&slot, read, window, cx);
        });
        let slots = self.slots.clone();
        let typed = cx.subscribe_in(form, window, move |this, form, event: &FormTyped, window, cx| {
            let Some(now) = read(this, window).filter(|now| now.form.entity_id() == form.entity_id()) else { return };
            let Some((plugin, name)) = spec::parts(&event.key) else { return };
            let Some(entry) = now.entries.iter().find(|entry| entry.plugin == plugin && !entry.values.failed) else { return };
            for (key, block) in entry.plugin_views() {
                if block.kind != BlockKind::Preview || !block.watch.iter().any(|watched| watched == name) { continue; }
                let slot = slots.borrow().get(&key).cloned();
                if let Some(slot) = slot { slot.redraw(cx); }
            }
        });
        self.heard = Some([load, typed]);
        if !self.displayed.is_empty() {
            form.update(cx, |form, cx| {
                for key in self.displayed.keys() { form.retry(key, cx); }
            });
        }
    }

    pub fn respec(
        &mut self, form: &Entity<Form>, mut made: FormSpec, entries: &[Entry], lang: Lang, window: &mut Window, cx: &mut App,
    ) {
        let previous = std::mem::take(&mut self.displayed);
        let mut redraw = Vec::new();
        let mut retry = Vec::new();
        for field in made.sections.iter_mut().flat_map(|s| &mut s.fields) {
            let Control::Embed { revision, .. } = &mut field.control else { continue };
            let Some((entry, block)) = find(entries, &field.key) else {
                if self.active(&field.key) { retry.push(field.key.clone()); }
                continue;
            };
            let current = inputs(entry, block, lang);
            if let Some(old) = previous.get(&field.key) && self.active(&field.key) {
                if old.block == *block && old.version == entry.values.version {
                    *revision = old.revision;
                    if old.inputs != current { redraw.push(field.key.clone()); }
                } else {
                    retry.push(field.key.clone());
                }
            }
            self.displayed.insert(field.key.clone(), Displayed {
                block: block.clone(), version: entry.values.version.clone(), revision: *revision, inputs: current,
            });
        }
        form.update(cx, |form, cx| {
            for key in retry { form.retry(&key, cx); }
            form.respec(made, window, cx);
            for key in redraw { form.redraw(&key, cx); }
        });
    }

    fn active(&self, key: &SharedString) -> bool {
        self.slots.borrow().get(key).is_some_and(|slot| slot.active())
    }

    pub fn redraw(&self, plugin: &str, view: &str, cx: &mut App) {
        let slots: Vec<_> = self.slots.borrow().values()
            .filter(|slot| slot.plugin == plugin && slot.surface.id == view).cloned().collect();
        for slot in slots { slot.redraw(cx); }
    }

    pub fn abandon(&self, cx: &mut App) {
        let slots: Vec<_> = self.slots.borrow().values().cloned().collect();
        for slot in slots { slot.retry(cx); }
    }

    pub fn close(&mut self, cx: &mut App) {
        self.heard = None;
        self.abandon(cx);
        self.displayed.clear();
    }
}

impl ViewForm<'_> {
    fn begin(
        &self, slots: &Slots, host: ViewHost, key: &SharedString, request: Request, window: &Window, cx: &mut App,
    ) -> Option<Rc<ViewSlot>> {
        let (entry, block) = find(self.entries, key)?;
        let plugin = host.kernel().plugins().into_iter().find(|one| *one.id == *entry.plugin)?;
        if !matches!(plugin.status, Status::Running | Status::Idle | Status::Starting) { return None; }
        let manifest = plugin.manifest?;
        if !declared(&manifest, entry, block) { return None; }
        let surface = Surface::new(Point::Settings, block.view_id.clone());
        if let Some(slot) = slots.borrow().get(key).cloned() {
            if slot.form_id() != self.form.entity_id() || slot.window.window_id() != window.window_handle().window_id()
                || !slot.matches(&host, &surface, &manifest) { return None; }
            slot.request.set(request);
            return Some(slot);
        }
        let slot = ViewSlot::new(host.clone(), window.window_handle(), self.form, key.clone(), surface, &manifest, request);
        let (weak, saved) = (Rc::downgrade(&slot), Rc::downgrade(slots));
        let joined = self.form.update(cx, |form, _| form.on_leave(key, request, move || {
            let Some(slot) = weak.upgrade() else { return };
            slot.leave();
            if let Some(slots) = saved.upgrade() {
                let mut slots = slots.borrow_mut();
                if slots.get(&slot.key).is_some_and(|now| Rc::ptr_eq(now, &slot)) {
                    slots.remove(&slot.key);
                }
            }
        }));
        if !joined { return None; }
        slots.borrow_mut().insert(key.clone(), slot.clone());
        host.join(&slot);
        Some(slot)
    }
}

fn load_view<V: 'static>(slot: &Rc<ViewSlot>, read: Read<V>, window: &mut Window, cx: &mut Context<V>) {
    let (request, active) = (slot.request(), Rc::downgrade(slot));
    let (kernel, plugin, surface) = (slot.kernel().clone(), slot.plugin.clone(), slot.surface.clone());
    let frame = Frame::new(request.width, request.height, request.dark);
    slot.task.replace(Some(cx.spawn_in(window, async move |this, cx| {
        let node = cx.background_spawn(async move {
            let bytes = kernel.render(&plugin, surface, frame).await.ok()?;
            decode(&bytes)
        }).await;
        let Some(slot) = active.upgrade().filter(|slot| slot.active() && slot.request() == request) else { return };
        let _ = this.update_in(cx, |this, window, cx| {
            let Some(now) = read(this, window) else { return slot.retry(cx) };
            if window.window_handle().window_id() != slot.window.window_id() || now.form.entity_id() != slot.form_id() {
                return slot.retry(cx);
            }
            if !now.form.read(cx).current(&slot.key, request) { return; }
            let draw = node.and_then(|node| {
                let (entry, block) = find(now.entries, &slot.key)?;
                if block.view_id != slot.surface.id || !slot.running() { return None; }
                slot.mount(node, now.preview(entry, block), window, cx)
            }).map(|draw| while_shown(draw, active));
            now.form.update(cx, |form, cx| form.loaded(&slot.key, request, draw, cx));
        });
    })));
}

fn while_shown(draw: Draw, active: Weak<ViewSlot>) -> Draw {
    Rc::new(move |window, cx| {
        let Some(slot) = active.upgrade().filter(|slot| slot.active() && slot.window.window_id() == window.window_handle().window_id()) else {
            return div().into_any_element();
        };
        let id = ElementId::from(("settings-view", slot.form_id()));
        let marker = window.use_keyed_state((id, slot.key.clone()), cx, |_, cx| {
            cx.on_release(move |slot: &mut Weak<ViewSlot>, cx| {
                if let Some(slot) = slot.upgrade() { slot.retry(cx); }
            }).detach();
            Weak::new()
        });
        marker.update(cx, |slot, _| *slot = active.clone());
        draw(window, cx)
    })
}

pub(crate) fn decode(bytes: &[u8]) -> Option<Node> {
    if bytes.len() > view::BYTE_LIMIT { return None; }
    let node = serde_json::from_slice::<Node>(bytes).ok()?;
    view::check(&node).ok()?;
    (!matches!(node, Node::Unknown(_))).then_some(node)
}
