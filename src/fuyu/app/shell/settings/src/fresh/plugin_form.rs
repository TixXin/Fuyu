use std::sync::Arc;

use app_kernel::{Kernel, supports_runtime};
use app_kit::form::{Form, FormAction, FormSpec};
use fuyu_api::{BlockKind, SettingKind};
use gpui::{Context, Entity, Window};

use super::{FreshSettings, pages};
use crate::{
    Word, option_load::{OptionForm, OptionLoad}, spec, view_mount::{ViewForm, ViewMount},
};

pub(super) struct PluginForm {
    mount: ViewMount,
    options: OptionLoad,
    kernel: Option<Arc<Kernel>>,
}

impl PluginForm {
    pub(super) fn new(form: &Entity<Form>, window: &mut Window, cx: &mut Context<FreshSettings>) -> Self {
        cx.subscribe_in(form, window, FreshSettings::plugin_action).detach();
        Self {
            mount: ViewMount::subscribe(form, window, cx, |this: &FreshSettings, _| {
                pages::plugin_of(&this.at)?;
                Some(ViewForm::new(&this.form, &this.known.facts.entries, &this.half_typed))
            }),
            options: OptionLoad::subscribe(form, window, cx, |this: &mut FreshSettings, _| {
                let plugin = pages::plugin_of(&this.at).filter(|_| this.loaded)?;
                OptionForm::new(&this.form, &mut this.known.facts.entries, plugin)
            }, FreshSettings::fill),
            kernel: None,
        }
    }
}

impl FreshSettings {
    pub fn connect_plugins(&mut self, kernel: Arc<Kernel>, cx: &mut Context<Self>) {
        if self.plugin_form.kernel.as_ref().is_some_and(|old| Arc::ptr_eq(old, &kernel)) {
            return;
        }
        self.plugin_form.options.connect_kernel(Arc::clone(&kernel), cx);
        self.plugin_form.kernel = Some(kernel);
        self.reload(cx);
    }

    pub(super) fn plugins_reloaded(&self, cx: &mut Context<Self>) {
        self.plugin_form.options.reloaded(cx);
    }

    pub(super) fn show_form(&mut self, made: FormSpec, window: &mut Window, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        self.plugin_form.mount.respec(&self.form, made, &self.known.facts.entries, lang, window, cx);
    }

    fn plugin_action(&mut self, _: &Entity<Form>, event: &FormAction, window: &mut Window, cx: &mut Context<Self>) {
        let FormAction::Run { key } = event else { return };
        let Some((plugin, name)) = spec::parts(key) else { return };
        if name == spec::RETRY {
            self.reload(cx);
        } else if let Some(id) = name.strip_prefix(spec::BLOCK) {
            let (plugin, id) = (plugin.to_owned(), id.to_owned());
            self.run_block(plugin, id, window, cx);
        }
    }

    fn run_block(&mut self, plugin: String, id: String, window: &mut Window, cx: &mut Context<Self>) {
        let lang = app_kit::Theme::of(cx).lang;
        let Some(kernel) = self.plugin_form.kernel.clone() else {
            self.say_problem(Word::NotDone, Word::PluginsNotRunning.text(lang), cx);
            return;
        };
        let runs = self.known.facts.card(&plugin).is_some_and(|card| supports_runtime(card.runtime));
        let Some(entry) = self.known.facts.entries.iter_mut().find(|entry| entry.plugin == plugin) else { return };
        let Some(block) = entry.values.blocks.iter().find(|block| block.id == id && block.kind == BlockKind::Action) else { return };
        if !runs || !entry.values.running || entry.values.busy.contains_key(&id) {
            return;
        }
        let command = block.command.clone();
        let watched = entry.settings.iter()
            .find(|field| field.key == block.result_from && field.kind != SettingKind::Password)
            .map(|field| field.key.clone());
        entry.values.busy.insert(id.clone(), true);
        self.fill(window, cx);
        cx.spawn_in(window, async move |this, cx| {
            let done = kernel.command(&plugin, &command, None).await.is_ok();
            let _ = this.update_in(cx, |this, window, cx| {
                if let Some(entry) = this.known.facts.entries.iter_mut().find(|entry| entry.plugin == plugin) {
                    entry.values.busy.remove(&id);
                    entry.values.results.insert(id, done);
                }
                if watched.is_some() {
                    this.reload(cx);
                }
                this.fill(window, cx);
            });
        }).detach();
    }
}
