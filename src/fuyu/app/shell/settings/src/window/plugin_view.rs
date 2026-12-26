use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    hash::{DefaultHasher, Hash, Hasher},
    rc::{Rc, Weak},
    sync::Arc,
};

use app_kernel::Kernel;
use app_kit::{Draw, Lang, form::{Control, Form, FormSpec}};
use fuyu_api::{BlockKind, Frame, Point, SettingKind, SettingsBlock, Surface, view::{self, Node}};
use gpui::{Context, SharedString, Subscription, Task, WeakEntity, Window};
use serde_json::Value;

use super::SettingsWindow;
use crate::{Entry, pages::PLUGINS, spec};

type Slot = RefCell<Option<Task<()>>>;

struct Displayed {
    surface: String,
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
pub(super) struct Views {
    pub(super) heard: Option<Subscription>,
    kernel: std::sync::Weak<Kernel>,
    waiting: bool,
    displayed: HashMap<SharedString, Displayed>,
    slots: Rc<RefCell<HashMap<SharedString, Rc<Slot>>>>,
}

impl Views {
    pub(super) fn active(&self, key: &SharedString) -> bool {
        self.slots.borrow().contains_key(key)
    }

    pub(super) fn slot(&self, key: &SharedString) -> Rc<Slot> {
        self.slots.borrow_mut().entry(key.clone()).or_default().clone()
    }

    pub(super) fn leave(&self, key: SharedString) -> impl FnOnce() + 'static {
        let slots = Rc::downgrade(&self.slots);
        move || {
            if let Some(slots) = slots.upgrade() {
                slots.borrow_mut().remove(&key);
            }
        }
    }
}

pub(super) fn while_shown(draw: Draw, key: SharedString, form: WeakEntity<Form>, active: Weak<Slot>) -> Draw {
    Rc::new(move |window, cx| {
        let marker = window.use_keyed_state((gpui::ElementId::from("settings-view"), key.clone()), cx, |_, cx| {
            let (form, key) = (form.clone(), key.clone());
            cx.on_release(move |slot: &mut Weak<Slot>, cx| {
                if slot.upgrade().is_some() {
                    let _ = form.update(cx, |form, cx| form.retry(&key, cx));
                }
            }).detach();
            Weak::new()
        });
        marker.update(cx, |slot, _| *slot = active.clone());
        draw(window, cx)
    })
}

pub(super) async fn render(kernel: Arc<Kernel>, plugin: String, surface: Surface, frame: Frame) -> Option<Node> {
    let package = kernel.plugins().into_iter().find(|one| *one.id == *plugin)?;
    let declared = package.manifest?.points.iter().any(|point| point.kind == Point::Settings && point.id == surface.id);
    if !declared || surface.point != Point::Settings || surface.instance.is_some() { return None; }
    let bytes = kernel.render(&plugin, surface, frame).await.ok()?;
    decode(&bytes)
}

fn decode(bytes: &[u8]) -> Option<Node> {
    if bytes.len() > view::BYTE_LIMIT { return None; }
    let node = serde_json::from_slice::<Node>(bytes).ok()?;
    view::check(&node).ok()?;
    (!matches!(node, Node::Unknown(_))).then_some(node)
}

impl Entry {
    pub fn plugin_views(&self) -> impl Iterator<Item = (SharedString, &SettingsBlock)> {
        self.values.blocks.iter()
            .filter(|block| matches!(block.kind, BlockKind::View | BlockKind::Preview))
            .map(|block| (spec::key(&self.plugin, &format!("{}{}", spec::BLOCK, block.id)), block))
    }

    pub fn preview_values(&self, block: &SettingsBlock, mut draft: BTreeMap<String, Value>) -> Option<BTreeMap<String, Value>> {
        if block.kind != BlockKind::Preview { return None; }
        draft.retain(|name, value| block.watch.contains(name) && self.settings.iter().any(|field| {
            field.key == *name && !matches!(field.kind, SettingKind::Password | SettingKind::File | SettingKind::Folder)
                && self.editable(field) && field.accepts(value)
        }));
        Some(draft)
    }
}

impl SettingsWindow {
    pub fn wait_for_plugin_pages(&mut self) {
        self.plugin_views.waiting = true;
    }

    pub(super) fn land_when_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_views.waiting {
            if self.facts.trouble.is_running || !self.facts.entries.is_empty() || !self.facts.cards.is_empty() {
                self.plugin_views.waiting = false;
                if matches!(self.landing, Some((PLUGINS, _, _))) {
                    self.problem = None;
                }
            } else if let Some((PLUGINS, plugin, _)) = &self.landing {
                self.chosen.clone_from(plugin);
                self.detail = plugin.is_some();
                self.problem = Some(spec::text(self.lang,
                    "插件系统尚未就绪。可以先改其他设置。", "Plugins are not ready yet. Other settings are available."));
                return;
            }
        }
        self.land(window, cx);
    }

    pub(super) fn form_with_plugin_views(&self, plugin: Option<&str>) -> FormSpec {
        if self.page != PLUGINS || plugin.is_none() || !self.facts.entries.iter().any(|entry| {
            entry.values.blocks.iter().any(|block| block.extra.contains_key("target"))
        }) {
            return self.shown().form(&self.now(), plugin);
        }
        let sections = spec::sections(&self.facts.entries, self.lang).into_iter()
            .filter_map(|(id, section)| (Some(id.as_str()) == plugin).then_some(section))
            .collect();
        FormSpec { name: self.shown().title(self.lang), sections, search: false }
    }

    pub(super) fn respec_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mut made = self.form_with_plugin_views(self.chosen.as_deref());
        let previous = std::mem::take(&mut self.plugin_views.displayed);
        let mut redraw = Vec::new();
        for field in made.sections.iter_mut().flat_map(|s| &mut s.fields) {
            let Control::Embed { revision, .. } = &mut field.control else { continue };
            let Some((plugin, name)) = spec::parts(&field.key) else { continue };
            let Some(entry) = self.facts.entries.iter().find(|e| e.plugin == plugin) else { continue };
            let Some(block) = entry.values.blocks.iter().find(|b| name.strip_prefix(spec::BLOCK) == Some(&b.id)) else { continue };
            let current = inputs(entry, block, self.lang);
            if let Some(old) = previous.get(&field.key)
                && self.plugin_views.active(&field.key)
                && old.surface == block.view_id && old.version == entry.values.version {
                *revision = old.revision;
                if old.inputs != current { redraw.push(field.key.clone()); }
            }
            self.plugin_views.displayed.insert(field.key.clone(), Displayed {
                surface: block.view_id.clone(), version: entry.values.version.clone(), revision: *revision, inputs: current,
            });
        }
        self.form.update(cx, |form, cx| {
            form.respec(made, window, cx);
            for key in redraw { form.redraw(&key, cx); }
        });
    }

    pub(super) fn plugin_form_visible(&self, window: &Window) -> bool {
        self.query.is_empty() && (self.page != PLUGINS || self.detail || f32::from(window.viewport_size().width) > 760.0)
    }

    pub(super) fn begin_plugin_pages(&mut self, kernel: &Arc<Kernel>, cx: &mut Context<Self>) -> bool {
        let next = Arc::downgrade(kernel);
        if self.plugin_views.kernel.ptr_eq(&next) { return false; }
        self.plugin_views.kernel = next;
        self.form.update(cx, |form, cx| {
            for key in self.plugin_views.displayed.keys() { form.retry(key, cx); }
        });
        true
    }

    pub fn drop_plugin_views(&self, plugin: &str, cx: &mut Context<Self>) {
        let Some(entry) = self.facts.entries.iter().find(|entry| entry.plugin == plugin) else { return };
        self.form.update(cx, |form, cx| {
            for (key, _) in entry.plugin_views() {
                form.retry(&key, cx);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use app_kernel::Status;
    use app_kit::{Spec, Theme, install};
    use fuyu_api::view::{column, input, text};
    use gpui::TestAppContext;
    use serde_json::json;

    use super::*;
    use crate::{Target, tests::{entry, lock, setting, source::{Told, card}}};

    fn preview() -> SettingsBlock {
        serde_json::from_value(json!({
            "id": "swatch", "kind": "preview", "view_id": "sample", "watch": ["caption", "other", "path"]
        })).unwrap()
    }

    #[test]
    fn only_watched_editable_values_reach_the_preview() {
        let mut hidden = setting("other", SettingKind::Text, json!(""));
        hidden.extra.insert("hidden".into(), json!(true));
        let owner = entry("one", vec![
            setting("caption", SettingKind::Text, json!("saved")),
            setting("unwatched", SettingKind::Text, json!("")),
            setting("path", SettingKind::Folder, json!("")),
            hidden,
        ]);
        let draft = ["caption", "unwatched", "path", "other"].into_iter()
            .map(|key| (key.to_owned(), json!("typed"))).collect::<BTreeMap<_, _>>();
        let mut block = preview();
        assert_eq!(owner.preview_values(&block, draft.clone()), Some(BTreeMap::from([("caption".into(), json!("typed"))])));
        assert_eq!(owner.values.get("caption"), Some(&json!("saved")));
        block.kind = BlockKind::View;
        assert!(owner.preview_values(&block, draft).is_none());
    }

    #[test]
    fn malformed_unknown_oversized_and_duplicate_inputs_fall_back() {
        assert!(decode(b"{").is_none());
        assert!(decode(br#"{"future":{}}"#).is_none());
        let mut bytes = serde_json::to_vec(&Node::from(text("ok"))).unwrap();
        assert!(decode(&bytes).is_some());
        bytes.resize(view::BYTE_LIMIT + 1, b' ');
        assert!(decode(&bytes).is_none());
        let input = Node::from(input("same", "name"));
        let invalid = Node::from(column([input.clone(), input]));
        assert!(decode(&serde_json::to_vec(&invalid).unwrap()).is_none());
    }

    #[gpui::test]
    fn a_late_owner_can_attach_to_another_page_without_changing_its_keys(cx: &mut TestAppContext) {
        cx.update(|cx| install(Theme::new(&Spec::default()), cx));
        let source = Arc::new(Told::default());
        let given = source.clone();
        let (settings, cx) = cx.add_window_view(|window, cx| {
            let mut settings = SettingsWindow::new(given, Target::Plugin("host".into()), window, cx);
            settings.wait_for_plugin_pages();
            settings
        });
        cx.run_until_parked();
        let mut view = preview();
        view.watch.clear();
        view.extra.insert("target".into(), json!("host"));
        let mut owner = entry("owner", vec![]);
        owner.values.running = true;
        owner.values.blocks.push(view);
        let host = entry("host", vec![setting("caption", SettingKind::Text, json!("ok"))]);
        {
            let mut facts = lock(&source.facts);
            facts.cards = vec![card("owner", Status::Running), card("host", Status::Running)];
            facts.entries = vec![owner, host];
            facts.trouble.is_running = true;
        }
        cx.update(|window, cx| settings.update(cx, |settings, cx| {
            assert!(settings.landing.is_some());
            settings.reload(window, cx);
        }));
        cx.run_until_parked();
        cx.update(|_, cx| {
            let settings = settings.read(cx);
            assert_eq!(settings.chosen.as_deref(), Some("host"));
            assert!(settings.landing.is_none());
            let keys = |id| settings.form_with_plugin_views(Some(id)).sections.into_iter()
                .flat_map(|section| section.fields).map(|field| field.key).collect::<Vec<_>>();
            let swatch = spec::key("owner", &format!("{}swatch", spec::BLOCK));
            assert!(keys("host").contains(&spec::key("host", "caption")));
            assert!(keys("host").contains(&swatch));
            assert!(!keys("owner").contains(&swatch));
        });
    }
}
