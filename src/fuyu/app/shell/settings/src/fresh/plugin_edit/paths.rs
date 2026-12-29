use std::path::{Path, PathBuf};

use app_kit::form::{Form, FormAction, FormBrowse, Value};
use fuyu_api::{BoxFuture, SettingKind};
use gpui::{Context, Entity, PathPromptOptions, SharedString, Window};

use super::{FreshSettings, Input, Target, Word};
use crate::fresh::try_update::TryUpdate;

impl FreshSettings {
    pub(super) fn browse(&mut self, form: &Entity<Form>, event: &FormBrowse, window: &mut Window, cx: &mut Context<Self>) {
        if form == &self.form && let Some(target) = self.plugin_target(&event.key)
            && event.folder == (target.field.kind == SettingKind::Folder)
        {
            self.choose_plugin_paths(target, window, cx);
        }
    }

    pub(super) fn plugin_action(&mut self, form: &Entity<Form>, event: &FormAction, window: &mut Window, cx: &mut Context<Self>) {
        if form != &self.form { return; }
        match event {
            FormAction::Browse { key } => {
                if let Some(target) = self.plugin_target(key) {
                    self.choose_plugin_paths(target, window, cx);
                }
            }
            FormAction::Paths { key, paths } => {
                if let Some(target) = self.plugin_target(key) {
                    self.plugin_paths(target, paths.clone(), window, cx);
                }
            }
            FormAction::Record { key, edit } => self.change_table(key, edit, window, cx),
            FormAction::Secret { key, replacement } => self.change_secret(key, replacement.clone(), window, cx),
            _ => {}
        }
    }

    fn choose_plugin_paths(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        if !target.path() { return; }
        let Ok(details) = target.field.details() else { return };
        let folder = target.field.kind == SettingKind::Folder;
        let chosen: BoxFuture<'static, Result<Option<Vec<PathBuf>>, ()>> = if !folder && details.mode == "save" {
            let old = target.snapshot.values().get(&target.field.key).and_then(|v| v.as_str());
            let path = Path::new(old.unwrap_or_default());
            let picked = cx.prompt_for_new_path(path.parent().unwrap_or(Path::new("")), path.file_name().and_then(|n| n.to_str()));
            Box::pin(async move { Ok(picked.await.map_err(|_| ())?.map_err(|_| ())?.map(|path| vec![path])) })
        } else {
            let picked = cx.prompt_for_paths(PathPromptOptions {
                files: !folder,
                directories: folder,
                multiple: details.multiple,
                prompt: None,
            });
            Box::pin(async move { picked.await.map_err(|_| ())?.map_err(|_| ()) })
        };
        self.plugin_edit.picking = Some(cx.spawn_in(window, async move |this, cx| {
            let paths = match chosen.await {
                Ok(Some(paths)) if !paths.is_empty() => paths,
                Ok(_) => return,
                Err(()) => {
                    this.try_update_in(cx, |this, _, cx| {
                        if this.current_target(&target) {
                            this.plugin_edit.picker = Some(Word::PluginEditPickFailed);
                            cx.notify();
                        }
                    });
                    return;
                }
            };
            let paths = paths.into_iter().map(|p| p.to_string_lossy().into_owned().into()).collect();
            this.try_update_in(cx, |this, window, cx| this.plugin_paths(target, paths, window, cx));
        }));
    }

    fn plugin_paths(&mut self, target: Target, paths: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>) {
        if !target.path() { return; }
        let current = self.known.plugins.get(target.plugin()).and_then(|result| result.as_ref().ok());
        if !self.current_target(&target) || !current.is_some_and(|owner| {
            owner.issued == target.issued && owner.stopped.get().is_none()
        }) {
            if self.at == target.page && !self.plugin_edit.failed.contains_key(target.plugin()) {
                self.plugin_edit.picker = Some(Word::PluginEditOldPicker);
                cx.notify();
            }
            return;
        }
        let Ok(details) = target.field.details() else { return };
        let value = if details.multiple {
            Value::Many(paths)
        } else if paths.is_empty() {
            Value::Text(SharedString::default())
        } else {
            Value::Text(paths[0].clone())
        };
        self.submit_plugin(Input { target, value: value.into() }, window, cx);
    }
}
