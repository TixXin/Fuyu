use app_kit::form::{Form, FormReset};
use gpui::{Context, Entity, SharedString, Window};

use super::{FreshSettings, Given, Input, is_table, pages, spec};

impl FreshSettings {
    pub(in crate::fresh) fn register_form_resets(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(plugin) = pages::plugin_of(&self.at) else {
            self.register_look_resets(window, cx);
            return;
        };
        let Some(Ok(owner)) = self.known.plugins.get(plugin) else { return };
        let keys = self.plugin_edit.fields.values().filter_map(|row| {
            let (id, key) = spec::parts(&row.key)?;
            if id != plugin || row.default.is_none() || row.control.value().is_none() {
                return None;
            }
            Some((row.key.clone(), owner.confirmed.is_set(key)))
        });
        self.form.update(cx, |form, cx| form.set_reset_keys(keys, cx));
    }

    pub(super) fn edit_plain(&mut self, key: &SharedString, value: Given, window: &mut Window, cx: &mut Context<Self>) {
        self.plugin_edit.submitted.remove(key);
        let target = self.plugin_edit.typing.remove(key).map(|input| input.target)
            .or_else(|| self.plugin_edit.released.remove(key))
            .or_else(|| self.plugin_target(key));
        if let Some(target) = target
            && !is_table(&target.field)
            && (!matches!(value, Given::Reset) || target.row.default.is_some())
        {
            self.problem = None;
            if !self.plugin_edit.has_read(self.reading.get()) {
                self.plugin_edit.typing.insert(key.clone(), Input { target, value });
                self.plugin_edit.submitted.insert(key.clone());
                self.panels.sync_plugin_inputs(&self.plugin_edit);
                self.fill(window, cx);
                cx.notify();
            } else {
                self.submit_plugin(Input { target, value }, window, cx);
            }
        } else {
            self.fill(window, cx);
            cx.notify();
        }
    }

    pub(in crate::fresh) fn form_reset(
        &mut self, form: &Entity<Form>, event: &FormReset, window: &mut Window, cx: &mut Context<Self>,
    ) {
        if form != &self.form { return; }
        if pages::plugin_of(&self.at).is_some() {
            self.edit_plain(&event.key, Given::Reset, window, cx);
        } else {
            self.look_reset(form, event, window, cx);
        }
    }
}
