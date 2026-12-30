use std::collections::{BTreeSet, HashMap};

use app_kernel::{PluginRecord, PluginState, Status};
use app_kit::{Lang, form::{Control, FormSpec}};
use fuyu_api::Setting;
use gpui::SharedString;

use super::{Entry, FreshSettings, Owner, State, Ticket, Word, availability::Access, pages, spec};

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
    pub(super) fn name_refreshes(&self, made: &mut FormSpec, lang: Lang) {
        let Some(plugin) = pages::plugin_of(&self.at) else { return };
        let facts = &self.known.facts;
        let rows = made.sections.iter().flat_map(|s| &s.fields);
        let mut titles: HashMap<_, _> = rows.clone().filter_map(|row| {
            let (id, name) = spec::parts(&row.key)?;
            if id != plugin || !matches!(row.control, Control::Refresh { .. }) { return None; }
            Some((name.strip_prefix(spec::OPTIONS)?.to_owned(), SharedString::default()))
        }).collect();
        if titles.is_empty() { return; }
        let mut counts = HashMap::new();
        for field in rows {
            let Some((id, key)) = spec::parts(&field.key) else { continue };
            if id != plugin { continue; }
            let Some(title) = titles.get_mut(key) else { continue };
            *title = if field.title.trim().is_empty() { key.to_owned().into() } else { field.title.clone() };
            *counts.entry(title.clone()).or_insert(0) += 1;
        }
        let suffix = facts.card(plugin).and_then(|card| {
            let mut same = facts.cards.iter().filter(|other| other.plugin != plugin
                && spec::said(&other.title, lang) == made.name);
            let first = same.next()?;
            Some(if first.runtime == card.runtime || same.any(|other| other.runtime == card.runtime) {
                plugin
            } else {
                Word::runtime(card.runtime).text(lang)
            })
        });
        for row in made.sections.iter_mut().flat_map(|s| &mut s.fields) {
            if !matches!(row.control, Control::Refresh { .. }) { continue; }
            let Some((id, name)) = spec::parts(&row.key) else { continue };
            let Some(key) = name.strip_prefix(spec::OPTIONS).filter(|_| id == plugin) else { continue };
            let name = titles.get(key).filter(|title| !title.is_empty()).map_or(key, |title| title.as_ref());
            let mut label = match lang {
                Lang::Zh => format!("刷新{name}选项"),
                Lang::En => format!("Refresh {name} choices"),
            };
            if counts.get(name).is_some_and(|count| *count > 1) {
                label.push_str(&format!(" · {key}"));
            }
            if let Some(source) = suffix {
                label.push_str(&format!(" · {source}"));
            }
            row.title = label.into();
        }
    }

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

    pub(super) fn choice_access(&self, plugin: &str, source: &PluginState) -> Access {
        let offline = Access::Choices(Word::PluginChoicesOffline);
        let stopped = Access::Choices(Word::PluginChoicesStopped);
        if !available(source) { return if source.status.is_none() { offline } else { stopped }; }
        let Some(kernel) = &self.plugin_form.kernel else { return offline };
        let Some(PluginRecord::Installed(active)) = kernel.plugin_states().remove(plugin) else { return offline };
        if source.same_package(&active) != Some(true) || active.status.is_none() || active.update_pending { return offline; }
        if !available(&active) { return stopped; }
        Access::Ready
    }

    pub(in crate::fresh) fn option_problem(&self, plugin: &str) -> Option<Word> {
        let access = self.plugin_access(plugin);
        self.refresh_if_blocked(access);
        access.problem()
    }

    pub(super) fn choice_available(&self, entry: &Entry, field: &Setting) -> bool {
        let Some(Ok(owner)) = self.known.plugins.get(&entry.plugin) else { return false };
        pages::plugin_of(&self.at) == Some(entry.plugin.as_str())
            && self.option_problem(&entry.plugin).is_none()
            && self.plugin_edit.waiting(entry, field, owner, self.plugin_edit.lang).is_none()
            && entry.values.results.get(&field.key) != Some(&false) && entry.ready(field)
    }

    pub(super) fn option_blocks(&self, lang: Lang, access: Access) -> HashMap<SharedString, SharedString> {
        let mut blocked = HashMap::new();
        let Some(plugin) = pages::plugin_of(&self.at) else { return blocked };
        let Some(entry) = self.known.facts.entries.iter().find(|entry| entry.plugin == plugin) else { return blocked };
        if !entry.values.running { return blocked; }
        let problem = access.problem().map(|why| why.shared(lang));
        let owner = self.known.plugins.get(plugin).and_then(|source| source.as_ref().ok());
        for field in entry.settings.iter().filter(|s| dynamic(s)) {
            let key = spec::key(plugin, &field.key);
            if let Some(why) = problem.clone().or_else(|| self.plugin_edit.waiting(entry, field, owner?, lang)) {
                let refresh = spec::key(plugin, &format!("{}{}", spec::OPTIONS, field.key));
                let refresh_reason = if matches!(access, Access::Choices(_)) { why.clone() }
                    else { Word::PluginEditLocked.shared(lang) };
                blocked.insert(refresh, refresh_reason);
                blocked.insert(key, why);
            } else if entry.values.results.get(&field.key) == Some(&false) && entry.ready(field) {
                blocked.insert(key, spec::text(lang, "没取到选项，请刷新重试", "Could not load choices. Refresh to retry."));
            }
        }
        blocked
    }
}
