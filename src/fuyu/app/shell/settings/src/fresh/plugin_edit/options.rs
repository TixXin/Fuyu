use std::collections::{BTreeMap, BTreeSet, HashMap};

use app_kernel::{PluginRecord, PluginState, Status};
use app_kit::{Lang, form::Control};
use fuyu_api::Setting;
use gpui::SharedString;

use super::{Entry, FreshSettings, Owner, State, Ticket, Word, pages, spec};

fn available(state: &PluginState) -> bool {
    state.saved_on() && !state.paused && !state.runtime_blocked && !state.update_pending
        && matches!(state.status, Some(Status::Running | Status::Idle | Status::Starting))
}

pub(super) fn dynamic(field: &Setting) -> bool {
    field.extra.contains_key("options_from")
}

fn parents(entry: &Entry, field: &Setting) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut remaining = field.dependencies();
    while let Some(key) = remaining.pop() {
        if !seen.insert(key.clone()) { continue; }
        if let Some(parent) = entry.settings.iter().find(|s| s.key == key) {
            remaining.extend(parent.dependencies());
        }
    }
    seen
}

impl State {
    pub(in crate::fresh) fn has_input(&self, key: &SharedString) -> bool {
        self.typing.contains_key(key) || self.cells.contains_key(key)
    }

    fn inputs<'a>(&'a self, key: &'a SharedString) -> impl Iterator<Item = &'a SharedString> {
        let rows = match self.fields.get(key).map(|row| &row.control) {
            Some(Control::Records { rows, .. }) => rows.as_slice(),
            _ => &[],
        };
        std::iter::once(key).chain(rows.iter().flat_map(|row| row.cells.iter().map(|cell| &cell.key)))
    }

    fn waiting(&self, entry: &Entry, field: &Setting, owner: &Owner, lang: Lang) -> Option<SharedString> {
        let confirmed = owner.confirmed.values();
        let unavailable = || Word::PluginEditUnavailable.shared(lang);
        if confirmed.get(&field.key) != Some(entry.now(field)) { return Some(unavailable()); }
        for name in parents(entry, field) {
            let Some(parent) = entry.settings.iter().find(|s| s.key == name) else {
                return Some(unavailable());
            };
            if confirmed.get(&name) != Some(entry.now(parent)) {
                return Some(unavailable());
            }
            let key = spec::key(&entry.plugin, &name);
            let reason = if self.pending.contains_key(&key) {
                Word::SavingSetting
            } else if self.tables.contains_key(&key) || self.inputs(&key).any(|input| self.has_input(input)) {
                Word::PluginEditDraft
            } else {
                continue;
            };
            return Some(format!("{} · {}", spec::said(&parent.title, lang), reason.text(lang)).into());
        }
        None
    }
}

impl FreshSettings {
    pub(super) fn start_option_write(&mut self, ticket: &Ticket) {
        if let Some(Ok(owner)) = self.known.plugins.get_mut(&ticket.plugin) {
            owner.writing.insert(ticket.serial, self.form.entity_id());
            self.plugin_form.options.writing();
        }
    }

    pub(in crate::fresh) fn resume_option_writes(&mut self) {
        let Some(plugin) = pages::plugin_of(&self.at) else { return };
        let Some(Ok(owner)) = self.known.plugins.get_mut(plugin) else { return };
        for form in owner.writing.values_mut() {
            *form = self.form.entity_id();
            self.plugin_form.options.writing();
        }
    }

    pub(in crate::fresh) fn options_watch(&self, key: &SharedString) -> bool {
        let Some(plugin) = pages::plugin_of(&self.at) else { return false };
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else { return false };
        entry.settings.iter().filter(|s| dynamic(s)).any(|s| {
            parents(entry, s).iter().any(|name| {
                self.plugin_edit.inputs(&spec::key(plugin, name)).any(|input| input == key)
            })
        })
    }

    pub(in crate::fresh) fn option_problem(&self, plugin: &str) -> Option<Word> {
        if !self.loaded || self.reading.get() != self.plugin_edit.read {
            return Some(Word::ReadingSetting);
        }
        if let Some(failed) = self.plugin_edit.failed.get(plugin) {
            return Some(failed.reason);
        }
        let unavailable = Some(Word::PluginEditUnavailable);
        let Some(Ok(owner)) = self.known.plugins.get(plugin) else { return unavailable };
        if let Some(error) = owner.stopped.get() { return Some(super::fields::message(*error)); }
        let Some(kernel) = &self.plugin_form.kernel else { return unavailable };
        let Some(PluginRecord::Installed(source)) = self.source.plugin_states().and_then(|mut all| all.remove(plugin))
            else { return unavailable };
        let Some(PluginRecord::Installed(active)) = kernel.plugin_states().remove(plugin) else { return unavailable };
        if !available(&source) || !available(&active) || !owner.confirmed.matches_state(&source)
            || source.same_package(&active) != Some(true) {
            return unavailable;
        }
        None
    }

    pub(super) fn choice_available(&self, entry: &Entry, field: &Setting) -> bool {
        let Some(Ok(owner)) = self.known.plugins.get(&entry.plugin) else { return false };
        pages::plugin_of(&self.at) == Some(entry.plugin.as_str())
            && self.option_problem(&entry.plugin).is_none()
            && self.plugin_edit.waiting(entry, field, owner, self.plugin_edit.lang).is_none()
            && entry.values.results.get(&field.key) != Some(&false) && entry.ready(field)
    }

    pub(super) fn option_blocks(&self, lang: Lang, errors: &mut BTreeMap<String, Word>) -> HashMap<SharedString, SharedString> {
        let mut blocked = HashMap::new();
        let Some(plugin) = pages::plugin_of(&self.at) else { return blocked };
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else { return blocked };
        if !entry.values.running || !entry.settings.iter().any(dynamic) { return blocked; }
        let problem = self.option_problem(plugin).map(|why| {
            if why == Word::ReadingSetting { return why.shared(lang); }
            errors.entry(plugin.to_owned()).or_insert(why);
            Word::PluginEditLocked.shared(lang)
        });
        let owner = self.known.plugins.get(plugin).and_then(|source| source.as_ref().ok());
        for field in entry.settings.iter().filter(|s| dynamic(s)) {
            let key = spec::key(plugin, &field.key);
            if let Some(why) = problem.clone().or_else(|| self.plugin_edit.waiting(entry, field, owner?, lang)) {
                let refresh = spec::key(plugin, &format!("{}{}", spec::OPTIONS, field.key));
                blocked.insert(refresh, Word::PluginEditLocked.shared(lang));
                blocked.insert(key, why);
            } else if entry.values.results.get(&field.key) == Some(&false) && entry.ready(field) {
                blocked.insert(key, spec::text(lang, "没取到选项，请刷新重试", "Could not load choices. Refresh to retry."));
            }
        }
        blocked
    }
}
