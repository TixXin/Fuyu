use app_kit::form::{Control, Form, FormReset, FormSpec, Value};
use gpui::{Context, Entity, SharedString, Window};

use super::{Entry, Issue, Owner, Setting, SettingKind, SettingsWindow, edits::Input, ordinary, pages, spec};

pub(super) fn resettable(field: &Setting) -> bool {
    !field.default.is_null() && !spec::table::is_table(field)
}

impl Owner {
    fn reset_field<'a>(&self, entry: &'a Entry, name: &str) -> Option<&'a Setting> {
        let field = entry.settings.iter().find(|field| field.key == name)?;
        if entry.plugin != self.opened.manifest.id || entry.values.version != self.opened.manifest.version
            || !self.confirmed.values().contains_key(name) || !entry.values.contains_key(name)
            || !ordinary(field) || !entry.editable(field)
        {
            return None;
        }
        Some(field)
    }

    fn reset_state(&self, entry: &Entry, name: &str) -> Option<bool> {
        resettable(self.reset_field(entry, name)?).then(|| self.overridden(name))
    }

    fn can_reset_records(&self, entry: &Entry, name: &str) -> bool {
        let Some(field) = self.reset_field(entry, name) else { return false };
        spec::table::is_table(field) && !field.default.is_null()
            && !matches!(self.tail.get(), Some(Err(_)))
            && (self.overridden(name) || entry.values.drafts.contains_key(name))
    }
}

impl SettingsWindow {
    pub(super) fn plugin_resets(&mut self, made: &mut FormSpec) -> Vec<(SharedString, bool)> {
        if !matches!(self.page, pages::PLUGINS | pages::CHANGED) { return Vec::new(); }
        let mut installed = std::collections::BTreeMap::new();
        if self.loaded && let Some(kernel) = self.writes.kernel() {
            for plugin in kernel.plugins() {
                let Some(owner) = self.forms.owners.get(plugin.id.as_ref()) else { continue };
                if owner.opened.matches(&plugin) && owner.confirmed.matches_manifest(&owner.opened.manifest)
                    && !matches!(owner.tail.get(), Some(Err(_)))
                {
                    installed.insert(plugin.id, owner);
                }
            }
        }
        let mut keys = Vec::new();
        for row in made.sections.iter_mut().flat_map(|section| &mut section.fields) {
            if !self.plugin_key(&row.key) { continue; }
            let Some((plugin, name)) = spec::parts(&row.key) else { continue };
            if let Control::Records { changed, .. } = &mut row.control {
                *changed = row.blocked.is_empty() && installed.get(plugin).is_some_and(|owner| {
                    self.plugin_entry(plugin).is_some_and(|entry| owner.can_reset_records(entry, name))
                });
                if *changed { self.forms.record_resets.insert(row.key.clone()); }
                continue;
            }
            if row.default.is_none() || !row.blocked.is_empty() { continue; }
            if let Some(owner) = installed.get(plugin)
                && let Some(entry) = self.plugin_entry(plugin)
                && let Some(overridden) = owner.reset_state(entry, name)
                && row.control.value().is_some()
            {
                keys.push((row.key.clone(), overridden));
            } else {
                row.default = None;
            }
        }
        keys
    }

    fn shows_plugin(&self, plugin: &str) -> bool {
        self.loaded && (self.page == pages::CHANGED
            || self.page == pages::PLUGINS && self.chosen.as_deref() == Some(plugin))
    }

    pub(in crate::window) fn plugin_control(&self, key: &str, cx: &Context<Self>) -> Option<Value> {
        let (plugin, _) = spec::parts(key)?;
        if !self.shows_plugin(plugin) { return None; }
        self.form.read(cx).value(key)
    }

    pub(in crate::window) fn current_plugin_change(&self, key: &str, value: &Value, cx: &Context<Self>) -> bool {
        let Some(shown) = self.plugin_control(key, cx) else { return false };
        let Some((plugin, name)) = spec::parts(key) else { return false };
        let Some(entry) = self.plugin_entry(plugin) else { return false };
        let Some(field) = entry.settings.iter().find(|field| field.key == name) else { return false };
        match field.kind {
            SettingKind::Text | SettingKind::Multiline | SettingKind::Time | SettingKind::Number | SettingKind::Slider => shown == *value,
            _ => true,
        }
    }

    pub(in crate::window) fn reset_plugin(
        &mut self, form: &Entity<Form>, event: &FormReset, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let key = &event.key;
        if !self.owns_form(form, window) || !self.plugin_form_visible(window) || self.plugin_control(key, cx).is_none()
        {
            return;
        }
        if self.check_reset(key, window, cx, |owner, entry, name| owner.reset_state(entry, name) == Some(true)) {
            self.submit(Input::Reset(key.clone()), window, cx);
        }
    }

    pub(super) fn allow_record_reset(&mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>) -> bool {
        self.forms.record_resets.contains(key) && self.plugin_form_visible(window)
            && self.check_reset(key, window, cx, Owner::can_reset_records)
    }

    fn check_reset(
        &mut self, key: &SharedString, window: &mut Window, cx: &mut Context<Self>,
        allowed: impl FnOnce(&Owner, &Entry, &str) -> bool,
    ) -> bool {
        let Some((plugin, name)) = spec::parts(key) else { return false };
        if !self.shows_plugin(plugin) { return false; }
        let Some(owner) = self.forms.owners.get(plugin) else { return false };
        let Some(entry) = self.plugin_entry(plugin) else { return false };
        if !allowed(owner, &owner.projected(entry), name) { return false; }
        if !owner.confirmed.matches_manifest(&owner.opened.manifest)
            || !self.writes.kernel().is_some_and(|kernel| owner.opened.installed(&kernel))
        {
            self.review.insert(key.to_string(), None);
            self.show_review(Issue::Changed.message(self.lang));
            self.rebuild(window, cx);
            self.reload(window, cx);
            return false;
        }
        true
    }
}
