use std::{borrow::Cow, collections::{BTreeMap, BTreeSet}};

use app_kit::form::{Control, Field, Form, FormSpec, Section};
use gpui::{AppContext, Context, Entity, Subscription, Window};

use super::{Entry, Lang, Owner, SettingsWindow, ordinary, pages, spec};

#[cfg(test)]
mod tests;

pub(in crate::window) struct ChangedForm {
    regular: Entity<Form>,
    _heard: [Subscription; 5],
}

impl SettingsWindow {
    pub(in crate::window) fn leave_changed_form(&mut self) {
        if let Some(changed) = self.plugin_views.changed.take() {
            self.forms.record_resets.clear();
            self.forms.path_form = Default::default();
            self.form = changed.regular;
        }
    }

    pub(super) fn enter_changed_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.plugin_views.changed.is_some() { return; }
        self.forms.path_form = Default::default();
        self.plugin_views.mount.respec(&self.form, FormSpec::default(), &self.facts.entries, self.lang, window, cx);
        let form = cx.new(|cx| Form::new(FormSpec::default(), cx));
        let heard = [
            cx.subscribe_in(&form, window, Self::hear),
            cx.subscribe_in(&form, window, Self::reset_plugin),
            cx.subscribe_in(&form, window, Self::plugin_form),
            cx.subscribe_in(&form, window, Self::browse),
            cx.subscribe_in(&form, window, Self::note_typed),
        ];
        self.plugin_views.changed = Some(ChangedForm {
            regular: std::mem::replace(&mut self.form, form),
            _heard: heard,
        });
    }

    pub(in crate::window) fn changed_sections(&self) -> Vec<Section> {
        let mut installed = BTreeMap::new();
        let kernel = self.writes.kernel();
        if self.loaded && let Some(kernel) = &kernel {
            for plugin in kernel.plugins() {
                let Some(owner) = self.forms.owners.get(plugin.id.as_ref()) else { continue };
                if owner.opened.matches(&plugin) && owner.confirmed.matches_manifest(&owner.opened.manifest)
                    && !matches!(owner.tail.get(), Some(Err(_)))
                {
                    installed.insert(plugin.id, owner);
                }
            }
        }
        let mut seen = BTreeSet::new();
        let plugins = self.facts.entries.iter().filter_map(|entry| {
            if entry.values.failed || entry.settings.is_empty() { return None; }
            let owner = installed.get(entry.plugin.as_str()).copied();
            let mut shown = match owner {
                Some(owner) => {
                    if owner.opened.manifest.version != entry.values.version { return None; }
                    if entry.values.drafts.is_empty() && !entry.settings.iter().any(|s| owner.overridden(&s.key)) {
                        return None;
                    }
                    owner.projected(entry)
                }
                None if kernel.is_none() => Cow::Borrowed(entry),
                None => return None,
            };
            if !shown.values.blocks.is_empty() {
                shown.to_mut().values.blocks.clear();
            }
            let (_, mut section) = spec::sections(std::slice::from_ref(shown.as_ref()), self.lang).pop()?;
            section.fields.retain_mut(|row| {
                keep(row, &shown, owner, self.lang) && seen.insert(row.key.clone())
            });
            Some(section)
        });
        pages::changed(&self.now(), plugins.collect())
    }
}

fn keep(row: &mut Field, entry: &Entry, owner: Option<&Owner>, lang: Lang) -> bool {
    let Some((plugin, name)) = spec::parts(&row.key) else { return false };
    if plugin != entry.plugin { return false; }
    let records = matches!(row.control, Control::Records { .. });
    if !records && row.default.is_none() { return false; }
    let draft = records && entry.values.drafts.contains_key(name);
    if !draft && owner.is_some_and(|owner| !owner.overridden(name)) { return false; }
    let Some(field) = entry.settings.iter().find(|field| field.key == name) else { return false };
    if field.default.is_null() || !ordinary(field) { return false; }
    if draft {
        let label = spec::text(lang, "未保存的草稿", "Unsaved draft");
        row.help = if row.help.is_empty() { label } else { format!("{label} · {}", row.help).into() };
    }
    if row.changed() { return true; }
    let Some(owner) = owner else { return false };
    owner.confirmed.values().contains_key(name)
        && entry.values.contains_key(name) && row.blocked.is_empty() && entry.editable(field)
        && (records || row.control.value().is_some())
}
