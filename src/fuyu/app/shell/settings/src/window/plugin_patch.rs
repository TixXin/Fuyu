mod changed;
mod edits;
mod records;
mod reset;
#[cfg(test)]
mod tests;

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, OnceLock},
};

use app_kernel::{Kernel, SettingsError, SettingsSnapshot, Status};
use app_kit::Lang;
use fuyu_api::{BlockKind, Manifest, Setting, SettingKind};
use gpui::{Context, SharedString, Window};
use serde_json::Value as Json;

use super::{SettingsWindow, pages, writes::paths_fit};
use crate::{Entry, Facts, spec, store};

pub(super) use changed::ChangedForm;

type Values = BTreeMap<String, Json>;
pub(super) type Edits = BTreeMap<String, Option<Json>>;
type Receipt = Arc<OnceLock<Result<SettingsSnapshot, Issue>>>;

#[derive(Clone, Copy)]
enum Issue {
    Changed,
    Busy,
    Path,
    Invalid,
    Blocked,
    Failed,
}

impl From<SettingsError> for Issue {
    fn from(error: SettingsError) -> Self {
        match error {
            SettingsError::NotInstalled | SettingsError::Conflict => Self::Changed,
            SettingsError::Busy => Self::Busy,
            SettingsError::Invalid { .. } | SettingsError::TooLarge { .. } => Self::Invalid,
            SettingsError::ReadFailed | SettingsError::SaveFailed | SettingsError::Unavailable => Self::Failed,
        }
    }
}

impl Issue {
    fn message(self, lang: Lang) -> SharedString {
        match self {
            Self::Changed => spec::text(lang, "插件或设置刚变了，看一眼再改", "Plugin or settings changed. Review before editing again."),
            Self::Busy => spec::text(lang, "插件正忙，等一会儿再改", "Plugin busy. Review before editing again."),
            Self::Path => spec::text(lang, "看看路径、类型和扩展名对不对", "Check the path, type and extension."),
            Self::Invalid => spec::text(lang, "看看格式和大小对不对", "Check the format and size of the settings."),
            Self::Blocked => spec::text(lang,
                "列表有改动已隐藏或停用，未保存。重新启用并通过检查后会保存整表，也可以还原列表。",
                "Some edits are hidden or disabled. List not saved. Re-enable them to save the full list once valid, or reset it."),
            Self::Failed => spec::text(lang, "没存上，看一眼现在的值再改", "Could not save plugin settings. Review before editing again."),
        }
    }
}

struct Opened {
    manifest: Arc<Manifest>,
}

impl Opened {
    fn matches(&self, plugin: &app_kernel::Plugin) -> bool {
        plugin.id.as_ref() == self.manifest.id.as_str()
            && plugin.version == self.manifest.version && plugin.runtime == self.manifest.runtime
            && !matches!(plugin.status, Status::Updating)
            && plugin.manifest.as_ref().is_some_and(|m| Arc::ptr_eq(m, &self.manifest))
    }

    fn installed(&self, kernel: &Kernel) -> bool {
        kernel.plugins().iter().any(|plugin| self.matches(plugin))
    }
}

struct Owner {
    opened: Arc<Opened>,
    confirmed: SettingsSnapshot,
    tail: Receipt,
    pending: BTreeMap<String, (Option<Json>, Receipt)>,
}

impl Owner {
    fn new(manifest: Arc<Manifest>, snapshot: SettingsSnapshot) -> Self {
        Self {
            opened: Arc::new(Opened { manifest }),
            confirmed: snapshot.clone(),
            tail: Arc::new(OnceLock::from(Ok(snapshot))),
            pending: BTreeMap::new(),
        }
    }

    fn overridden(&self, name: &str) -> bool {
        self.pending.get(name).map_or_else(|| self.confirmed.is_set(name), |(value, _)| value.is_some())
    }

    fn project(&self, entry: &mut Entry) {
        for (key, (value, _)) in &self.pending {
            if let Some(field) = entry.settings.iter().find(|s| s.key == *key) {
                entry.values.insert(key.clone(), value.as_ref().unwrap_or(&field.default).clone());
            }
        }
    }

    fn projected<'a>(&self, entry: &'a Entry) -> std::borrow::Cow<'a, Entry> {
        let mut shown = std::borrow::Cow::Borrowed(entry);
        if !self.pending.is_empty() {
            self.project(shown.to_mut());
        }
        shown
    }

    fn queue(&mut self, edits: Edits) -> Patch {
        let next = Receipt::default();
        let mut values = Values::new();
        let mut clear = BTreeSet::new();
        for (key, edit) in edits {
            self.pending.insert(key.clone(), (edit.clone(), next.clone()));
            match edit {
                Some(value) => { values.insert(key, value); }
                None => { clear.insert(key); }
            }
        }
        let prior = std::mem::replace(&mut self.tail, next.clone());
        Patch { opened: self.opened.clone(), prior, next, values, clear }
    }
}

#[derive(Default)]
pub(super) struct Forms {
    owners: BTreeMap<String, Owner>,
    typing: BTreeMap<String, edits::Input>,
    tables: changed::Tables,
    record_resets: BTreeSet<SharedString>,
    path_form: Arc<()>,
}

pub(super) async fn read(facts: &mut Facts, kernel: Option<Arc<Kernel>>) -> Forms {
    let mut forms = Forms::default();
    let Some(kernel) = kernel else { return forms };
    let plugins = kernel.plugins();
    let mut values = BTreeMap::new();
    for plugin in &plugins {
        let Some(manifest) = &plugin.manifest else { continue };
        if manifest.id != plugin.id.as_ref() || manifest.version != plugin.version
            || manifest.runtime != plugin.runtime || matches!(plugin.status, Status::Updating) {
            continue;
        }
        let Ok(snapshot) = kernel.settings_snapshot(plugin.id.as_ref()).await else { continue };
        if snapshot.matches_manifest(manifest) {
            values.insert(manifest.id.clone(), snapshot.values().clone());
            forms.owners.insert(manifest.id.clone(), Owner::new(manifest.clone(), snapshot));
        }
    }
    facts.entries = store::read_entries(&plugins, |id| values.remove(id).ok_or_else(String::new));
    let pages = store::settings_pages(&facts.entries);
    for card in &mut facts.cards {
        card.settings = pages.contains(&card.plugin);
    }
    forms
}

pub(super) struct Patch {
    opened: Arc<Opened>,
    prior: Receipt,
    next: Receipt,
    values: Values,
    clear: BTreeSet<String>,
}

pub(super) struct Reply {
    opened: Arc<Opened>,
    receipt: Receipt,
}

impl Patch {
    pub(super) async fn save(self, kernel: Option<Arc<Kernel>>) -> Reply {
        let result = match self.prior.get() {
            Some(Ok(expected)) if expected.matches_manifest(&self.opened.manifest) => {
                let manifest = &self.opened.manifest;
                let valid = manifest.settings.iter().all(|s| {
                    self.values.get(&s.key).is_none_or(|value| paths_fit(s, value))
                });
                match kernel {
                    None => Err(Issue::Failed),
                    Some(_) if !valid => Err(Issue::Path),
                    Some(_) if !self.records_allowed(expected.values()) => Err(Issue::Blocked),
                    Some(kernel) => kernel.patch_settings(&manifest.id, expected, self.values, self.clear)
                        .await.map_err(Issue::from),
                }
            }
            Some(Err(why)) => Err(*why),
            _ => Err(Issue::Changed),
        };
        let _ = self.next.set(result);
        Reply { opened: self.opened, receipt: self.next }
    }
}

impl Reply {
    pub(super) fn saved(&self) -> bool {
        matches!(self.receipt.get(), Some(Ok(_)))
    }
}

pub(super) struct Stamp {
    opened: Arc<Opened>,
    tail: Receipt,
    path_form: std::sync::Weak<()>,
}

impl Forms {
    pub(super) fn stamp(&self, plugin: &str) -> Option<Stamp> {
        let owner = self.owners.get(plugin)?;
        Some(Stamp {
            opened: owner.opened.clone(),
            tail: owner.tail.clone(),
            path_form: Arc::downgrade(&self.path_form),
        })
    }

    pub(super) fn same_form(&self, stamp: &Stamp) -> bool {
        self.owners.get(&stamp.opened.manifest.id)
            .is_some_and(|owner| Arc::ptr_eq(&owner.opened, &stamp.opened))
    }

    pub(super) fn current(&self, stamp: &Stamp) -> bool {
        self.owners.get(&stamp.opened.manifest.id).is_some_and(|owner| {
            Arc::ptr_eq(&owner.opened, &stamp.opened) && Arc::ptr_eq(&owner.tail, &stamp.tail)
                && !matches!(owner.tail.get(), Some(Err(_)))
        })
    }
}

impl Stamp {
    pub(super) fn owns(&self, key: &str) -> bool {
        self.path_form.upgrade().is_some()
            && spec::parts(key).is_some_and(|(plugin, _)| plugin == self.opened.manifest.id)
    }

    pub(super) fn installed(&self, kernel: &Kernel) -> bool {
        self.opened.installed(kernel)
    }

    pub(super) fn matches(&self, snapshot: &SettingsSnapshot) -> bool {
        snapshot.matches_manifest(&self.opened.manifest)
    }
}

fn ordinary(s: &Setting) -> bool {
    !matches!(s.kind, SettingKind::Password | SettingKind::Unknown)
        && !s.extra.contains_key("secret_id")
        && !matches!(s.kind, SettingKind::Hotkey if s.details().is_ok_and(|d| !d.command.is_empty()))
}

fn editable<'a>(entry: &'a Entry, name: &str) -> Option<&'a Setting> {
    entry.settings.iter().find(|field| field.key == name)
        .filter(|field| ordinary(field) && entry.values.contains_key(name) && entry.editable(field))
}

impl SettingsWindow {
    pub(super) fn plugin_key(&self, key: &str) -> bool {
        spec::parts(key).is_some_and(|(plugin, _)| {
            app_kernel::is_plugin_id(plugin) || self.facts.entries.iter().any(|e| e.plugin == plugin)
        })
    }

    pub(super) fn editable_plugin_field(&self, key: &str) -> Option<(Setting, Json)> {
        let (plugin, name) = spec::parts(key)?;
        let owner = self.forms.owners.get(plugin)?;
        let entry = owner.projected(self.plugin_entry(plugin)?);
        let field = editable(&entry, name)?;
        Some((field.clone(), entry.now(field).clone()))
    }

    pub(super) fn view_entries(&self) -> &[Entry] {
        let previews = self.facts.entries.iter().filter(|entry| {
            entry.values.running && !entry.values.failed
                && entry.values.blocks.iter().any(|block| block.kind == BlockKind::Preview
                    && block.watch.iter().any(|key| self.half_typed.contains_key(&spec::key(&entry.plugin, key))))
        });
        for entry in previews {
            let Some(owner) = self.forms.owners.get(&entry.plugin) else { return &[] };
            if !self.writes.kernel().is_some_and(|kernel| owner.opened.installed(&kernel)) {
                return &[];
            }
        }
        &self.facts.entries
    }

    pub(super) fn replace_forms(&mut self, mut forms: Forms, window: &mut Window, cx: &mut Context<Self>) {
        self.retire_inputs();
        for (plugin, old) in &self.forms.owners {
            if !forms.owners.get(plugin).is_some_and(|now| Arc::ptr_eq(&old.opened.manifest, &now.opened.manifest)) {
                self.drop_plugin_views(plugin, cx);
            }
        }
        if matches!(self.page, pages::PLUGINS | pages::CHANGED) && !self.facts.entries.is_empty() {
            let mut old = self.form_with_plugin_views(self.chosen.as_deref());
            for section in &mut old.sections {
                section.fields.retain(|field| {
                    !self.plugin_key(&field.key)
                        || matches!(field.control, app_kit::form::Control::Embed { .. })
                });
            }
            self.plugin_views.mount.respec(&self.form, old, &self.facts.entries, self.lang, window, cx);
        }
        self.leave_changed_form();
        forms.tables = self.forms.tables.retire();
        self.forms = forms;
    }

    pub(super) fn display_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.forms.record_resets.clear();
        if !matches!(self.page, pages::PLUGINS | pages::CHANGED) {
            self.leave_changed_form();
            self.forms.tables.clear();
        }
        let mut saved = Vec::new();
        for (index, entry) in self.facts.entries.iter_mut().enumerate() {
            if let Some(owner) = self.forms.owners.get(&entry.plugin) && !owner.pending.is_empty() {
                saved.push((index, entry.values.clone()));
                owner.project(entry);
            }
        }
        let drafts = self.facts.entries.iter().any(|entry| !entry.values.drafts.is_empty());
        if saved.is_empty() && !drafts && !matches!(self.page, pages::PLUGINS | pages::CHANGED) {
            self.respec_form(window, cx);
            self.look_up(cx);
            return;
        }
        let mut made = self.form_with_plugin_views(self.chosen.as_deref());
        self.select_form(window, cx);
        let resets = self.plugin_resets(&mut made);
        if drafts {
            for field in made.sections.iter_mut().flat_map(|section| &mut section.fields) {
                if field.wrong.is_empty() && matches!(field.control, app_kit::form::Control::Records { .. })
                    && let Some((plugin, key)) = spec::parts(&field.key)
                    && self.plugin_entry(plugin).is_some_and(|entry| entry.values.drafts.contains_key(key))
                {
                    field.wrong = Issue::Blocked.message(self.lang);
                }
            }
        }
        self.bind_tables(&mut made, window, cx);
        self.look_up(cx);
        for (index, values) in saved {
            self.facts.entries[index].values = values;
        }
        self.plugin_views.mount.respec(&self.form, made, &self.facts.entries, self.lang, window, cx);
        if !resets.is_empty() {
            self.form.update(cx, |form, cx| form.set_reset_keys(resets, cx));
        }
    }

    pub(super) fn receive_patch(&mut self, reply: Reply, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let plugin = &reply.opened.manifest.id;
        let owner = self.forms.owners.get_mut(plugin).filter(|owner| Arc::ptr_eq(&owner.opened, &reply.opened));
        let entry = self.facts.entries.iter_mut().find(|e| e.plugin == *plugin);
        let Some((owner, entry)) = owner.zip(entry) else {
            let saved = reply.saved();
            if !saved { self.reload(window, cx); }
            return saved;
        };
        match reply.receipt.get() {
            Some(Ok(snapshot)) if self.writes.kernel().is_some_and(|kernel| reply.opened.installed(&kernel)) => {
                owner.pending.retain(|name, (_, receipt)| {
                    if !Arc::ptr_eq(receipt, &reply.receipt) { return true; }
                    self.review.remove(&format!("{plugin} {name}"));
                    false
                });
                (*entry.values).clone_from(snapshot.values());
                owner.confirmed = snapshot.clone();
                self.rebuild(window, cx);
                true
            }
            result => {
                let why = match result {
                    Some(Err(why)) => *why,
                    _ => Issue::Changed,
                };
                for (name, (value, _)) in std::mem::take(&mut owner.pending) {
                    self.review.insert(format!("{plugin} {name}"), value);
                }
                self.show_review(why.message(self.lang));
                self.rebuild(window, cx);
                self.reload(window, cx);
                false
            }
        }
    }
}
