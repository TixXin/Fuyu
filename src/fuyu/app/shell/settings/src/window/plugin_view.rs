use std::{collections::BTreeMap, sync::Arc};

use app_kernel::Kernel;
use app_kit::form::{Form, FormSpec};
use fuyu_api::{BlockKind, SettingKind, SettingsBlock};
use gpui::{Context, Entity, SharedString, Window};
use serde_json::Value;

use super::SettingsWindow;
use crate::option_load::{OptionForm, OptionLoad};
use crate::{Entry, pages::PLUGINS, spec, view_mount::ViewMount};

pub(super) struct Views {
    pub(super) mount: ViewMount,
    pub(super) options: OptionLoad,
    kernel: std::sync::Weak<Kernel>,
    waiting: bool,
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
        Self { mount: ViewMount::default(), options, kernel: Default::default(), waiting: false }
    }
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
        let made = self.form_with_plugin_views(self.chosen.as_deref());
        self.plugin_views.mount.respec(&self.form, made, &self.facts.entries, self.lang, window, cx);
    }

    pub(super) fn plugin_form_visible(&self, window: &Window) -> bool {
        self.query.is_empty() && (self.page != PLUGINS || self.detail || f32::from(window.viewport_size().width) > 760.0)
    }

    pub(super) fn begin_plugin_pages(&mut self, kernel: &Arc<Kernel>) -> bool {
        let next = Arc::downgrade(kernel);
        if self.plugin_views.kernel.ptr_eq(&next) { return false; }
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
