use app_kit::form::{Control, Form, FormSpec};
use gpui::{AppContext, Context, Entity, Subscription, Window};

use super::{Origin, SettingsWindow, commands, message, spec};
use crate::pages::{CHANGED, SHORTCUTS};

pub(super) struct Mounted {
    regular: Entity<Form>,
    _heard: [Subscription; 5],
}

pub(super) struct Binding {
    pub(super) origin: Origin,
    _heard: [Subscription; 2],
}

impl SettingsWindow {
    pub(in crate::window) fn restore_command_form(&mut self) {
        self.command_keys.cancel();
        self.command_keys.binding = None;
        if let Some(mounted) = self.command_keys.mounted.take() {
            self.form = mounted.regular;
        }
    }

    pub(in crate::window) fn leave_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.command_keys.mounted.is_some() {
            self.form.update(cx, |form, cx| form.respec(FormSpec::default(), window, cx));
            self.leave_changed_form();
        }
        self.restore_command_form();
    }

    fn mount_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.leave_changed_form();
        self.plugin_views.mount.respec(&self.form, FormSpec::default(), &self.facts.entries, self.lang, window, cx);
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let heard = [
            cx.subscribe_in(&form, window, Self::hear),
            cx.subscribe_in(&form, window, Self::reset_plugin),
            cx.subscribe_in(&form, window, Self::plugin_form),
            cx.subscribe_in(&form, window, Self::browse),
            cx.subscribe_in(&form, window, Self::note_typed),
        ];
        self.command_keys.mounted = Some(Mounted {
            regular: std::mem::replace(&mut self.form, form),
            _heard: heard,
        });
    }

    pub(in crate::window) fn prepare_commands(&self, made: &mut FormSpec) {
        if !matches!(self.page, SHORTCUTS | CHANGED) { return; }
        let mut resets = Vec::new();
        let mut has_commands = false;
        for field in made.sections.iter_mut().flat_map(|section| &mut section.fields) {
            if !field.blocked.is_empty() { continue; }
            if self.page == CHANGED && self.plugin_key(&field.key) {
                if field.default.is_some() && field.control.value().is_some() {
                    resets.push((field.key.clone(), true));
                }
                continue;
            }
            if commands::parts(&field.key).is_none() || !matches!(field.control, Control::Shortcut { .. }) {
                continue;
            }
            let Some(original) = self.command_keys.rows.get(&field.key) else {
                field.blocked = message(&app_kernel::KeyError::Unavailable, self.lang);
                field.default = None;
                continue;
            };
            if self.command_keys.pending.is_some() || self.reading != self.command_keys.reading {
                field.blocked = spec::text(self.lang, "正在读取快捷键…", "Reading shortcuts…");
            } else if let Ok(snapshot) = original.snapshot() {
                resets.push((field.key.clone(), snapshot.override_key().is_some()));
                has_commands = true;
            }
        }
        if !has_commands { resets.clear(); }
        self.command_keys.resets.set(resets);
    }

    pub(in crate::window) fn display_with_commands(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let show = match self.page {
            SHORTCUTS => !self.command_keys.rows.is_empty(),
            CHANGED => self.command_keys.rows.values().any(|entry| {
                entry.row().key != entry.row().usual || entry.snapshot().is_ok_and(|s| s.override_key().is_some())
            }),
            _ => false,
        };
        if show && self.command_keys.mounted.is_none() {
            self.mount_commands(window, cx);
        }
        self.display_form(window, cx);
        if !show { return; }

        let origin = Origin {
            form: self.form.entity_id(), window: window.window_handle().window_id(),
            page: self.page, reading: self.command_keys.reading,
        };
        let state = &mut self.command_keys;
        if state.binding.as_ref().is_none_or(|binding| binding.origin != origin) {
            state.cancel();
            state.binding = Some(Binding {
                origin,
                _heard: [
                    cx.subscribe_in(&self.form, window, Self::listening),
                    cx.subscribe_in(&self.form, window, Self::reset_command),
                ],
            });
        }
        let resets = state.resets.take();
        if !resets.is_empty() {
            self.form.update(cx, |form, cx| form.set_reset_keys(resets, cx));
        }
    }
}
