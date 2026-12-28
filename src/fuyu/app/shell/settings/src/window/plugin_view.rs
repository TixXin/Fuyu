use std::{cell::Cell, collections::BTreeMap, sync::Arc};

use app_kernel::Kernel;
use app_kit::{
    form::{Control, Form, FormSpec, FormTyped, Value as InputValue},
    input::{EditorFocus, editor_focus},
};
use fuyu_api::{BlockKind, SettingKind, SettingsBlock};
use gpui::{Context, Entity, SharedString, Task, WeakEntity, Window};
use serde_json::Value;

use super::{SettingsWindow, plugin_patch::{ChangedForm, Edits, Stamp}};
use crate::option_load::{OptionForm, OptionLoad};
use crate::{Entry, pages::PLUGINS, spec, view_mount::ViewMount};

pub(super) struct Views {
    pub(super) mount: ViewMount,
    pub(super) options: OptionLoad,
    kernel: std::sync::Weak<Kernel>,
    waiting: bool,
    revision: Cell<usize>,
    has_options: Cell<bool>,
    drafts: Edits,
    pub(super) changed: Option<ChangedForm>,
}

impl Views {
    pub(super) fn new(form: &Entity<Form>, window: &mut Window, cx: &mut Context<SettingsWindow>) -> Self {
        let options = OptionLoad::subscribe(form, window, cx, |this, window| {
            if this.page != PLUGINS || !this.loaded || !this.plugin_form_visible(window) { return None; }
            let plugin = this.chosen.as_deref()?;
            let installed = this.writes.kernel().is_none_or(|kernel| {
                this.forms.stamp(plugin).is_some_and(|stamp| stamp.installed(&kernel))
            });
            Some(OptionForm::new(&this.form, &mut this.facts.entries, plugin)?.installed(installed))
        }, SettingsWindow::rebuild);
        Self {
            mount: ViewMount::default(), options, kernel: Default::default(), waiting: false,
            revision: Cell::new(0), has_options: Cell::new(false), drafts: Edits::new(),
            changed: None,
        }
    }
}

pub(super) struct ReloadTarget {
    pub(super) revision: usize,
    plugin: String,
    form: WeakEntity<Form>,
    stamp: Option<Stamp>,
    reading: u64,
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
    fn dynamic_plugin(&self) -> Option<&Entry> {
        if self.page != PLUGINS || !self.loaded || !self.query.is_empty()
            || !self.plugin_views.has_options.get() { return None; }
        self.plugin_entry(self.chosen.as_deref()?)
    }

    pub(super) fn reload_target(&self) -> Option<ReloadTarget> {
        let plugin = &self.dynamic_plugin()?.plugin;
        Some(ReloadTarget {
            revision: self.plugin_views.revision.get(),
            plugin: plugin.clone(), form: self.form.downgrade(),
            stamp: self.forms.stamp(plugin), reading: self.reading,
        })
    }

    pub(super) fn read_again(&mut self, target: &ReloadTarget, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = target.form.upgrade() else { return };
        let Some(entry) = self.dynamic_plugin() else { return };
        if !self.owns_form(&form, window) || !self.plugin_form_visible(window)
            || target.reading != self.reading || target.revision != self.plugin_views.revision.get()
            || entry.plugin != target.plugin
            || target.stamp.as_ref().is_some_and(|stamp| !self.forms.same_form(stamp))
        {
            return;
        }
        let drafts: Edits = self.half_typed.iter().filter_map(|(key, value)| {
            let (plugin, name) = spec::parts(key)?;
            if plugin != target.plugin { return None; }
            let field = entry.settings.iter().find(|field| field.key == name)?;
            if matches!(field.kind, SettingKind::Password | SettingKind::File | SettingKind::Folder)
                || field.extra.contains_key("secret_id") { return None; }
            let value = match value {
                InputValue::Text(text) => Value::from(text.to_string()),
                InputValue::Number(n) => Value::from(*n),
                _ => return None,
            };
            Some((key.to_string(), Some(value)))
        }).collect();
        let focus = editor_focus(window, cx);
        let untracked = drafts.is_empty() && !matches!(focus, EditorFocus::Floor | EditorFocus::Control)
            && entry.settings.iter().any(|field| matches!(field.kind,
                SettingKind::Password | SettingKind::List | SettingKind::Number | SettingKind::Time));
        if focus == EditorFocus::Composing || untracked {
            self.problem.get_or_insert_with(|| spec::text(self.lang,
                "请先完成当前输入，再重新读取。", "Finish editing before reloading."));
            cx.notify();
            return;
        }
        for key in drafts.keys() {
            self.note_plugin_input(&form, &FormTyped { key: key.clone().into(), value: None }, cx);
        }
        if !drafts.is_empty() {
            self.plugin_views.drafts = drafts;
            form.update(cx, |form, cx| form.respec(FormSpec::default(), window, cx));
        }
        self.loaded = false;
        self.asking = Task::ready(());
        self.plugin_views.options.cancel(cx);
        self.reload(window, cx);
        cx.notify();
    }

    pub fn wait_for_plugin_pages(&mut self) {
        self.plugin_views.waiting = true;
    }

    pub(super) fn land_when_ready(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.plugin_views.drafts.is_empty() {
            self.review.append(&mut self.plugin_views.drafts);
            if self.page == PLUGINS {
                self.problem.get_or_insert_with(|| spec::text(self.lang,
                    "草稿未保存。重新进入插件页可核对。", "Draft not saved. Reopen the plugin page to review it."));
            }
        }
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
        let mut made = self.plugin_form_spec(plugin);
        self.prepare_commands(&mut made);
        if self.chosen.as_deref() == plugin {
            let views = &self.plugin_views;
            views.revision.set(views.revision.get() + 1);
            views.has_options.set(self.page == PLUGINS && made.sections.iter().flat_map(|s| &s.fields)
                .any(|field| matches!(field.control, Control::Refresh { .. })));
        }
        made
    }

    fn plugin_form_spec(&self, plugin: Option<&str>) -> FormSpec {
        if self.page == crate::pages::CHANGED {
            return FormSpec { name: self.shown().title(self.lang), sections: self.changed_sections(), search: false };
        }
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
        let made = self.form_with_plugin_views(self.chosen.as_deref());
        self.plugin_views.mount.respec(&self.form, made, &self.facts.entries, self.lang, window, cx);
    }

    pub(super) fn plugin_form_visible(&self, window: &Window) -> bool {
        self.query.is_empty() && (self.page != PLUGINS || self.detail || f32::from(window.viewport_size().width) > 760.0)
    }

    pub(super) fn begin_plugin_pages(&mut self, kernel: &Arc<Kernel>) -> bool {
        let next = Arc::downgrade(kernel);
        if self.plugin_views.kernel.ptr_eq(&next) { return false; }
        self.leave_changed_form();
        self.restore_command_form();
        self.plugin_views.kernel = next;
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
mod reload;

#[cfg(test)]
mod tests {
    use app_kernel::Status;
    use app_kit::{Spec, Theme, install};
    use fuyu_api::view::{self, Node, column, input, text};
    use gpui::TestAppContext;
    use serde_json::json;

    use super::*;
    use crate::view_mount::decode;
    use crate::{Target, tests::{entry, lock, setting, source::{Told, card}}};

    fn preview() -> SettingsBlock {
        serde_json::from_value(json!({
            "id": "swatch", "kind": "preview", "view_id": "sample", "watch": ["caption", "other", "path", "file", "password", "number"]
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
            setting("file", SettingKind::File, json!("")),
            setting("password", SettingKind::Password, Value::Null),
            setting("number", SettingKind::Number, json!(1)),
            hidden,
        ]);
        let draft = ["caption", "unwatched", "path", "file", "password", "number", "other"].into_iter()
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
