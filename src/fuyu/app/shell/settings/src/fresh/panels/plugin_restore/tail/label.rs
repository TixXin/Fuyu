use std::rc::Rc;

use app_kit::Lang;
use fuyu_api::{SettingKind, Words};
use gpui::SharedString;

use super::super::{FreshSettings, Known, Word, pages, plugin};
use crate::{spec, store::ReadOwner};

pub(in super::super) struct Label {
    read: u64,
    owner: ReadOwner,
    runtime: Option<Word>,
    field: Words,
    group: Option<Words>,
    duplicate: bool,
}

fn runtime(known: &Known, owner: &str) -> Option<Word> {
    known.facts.card(owner).map(|card| Word::runtime(card.runtime))
}

fn parts(id: &str) -> Option<(&str, &str)> {
    let (owner, key) = spec::parts(pages::field_of(id)?)?;
    (plugin(id) == Some(owner)).then_some((owner, key))
}

impl Label {
    pub(in super::super) fn capture(known: &Known, id: &str, read: u64) -> Option<Rc<Self>> {
        let (owner, key) = parts(id)?;
        let entry = known.facts.entries.iter().find(|e| e.plugin == owner)?;
        let field = entry.settings.iter().find(|field| field.key == key)?;
        if !spec::shown(field) || field.extra.contains_key("secret_id")
            || matches!(field.kind, SettingKind::Password | SettingKind::Unknown | SettingKind::File | SettingKind::Folder)
        {
            return None;
        }
        let details = field.details().ok()?;
        let legacy = entry.values.groups.is_empty() && !details.page.is_empty();
        let section = if legacy || details.section.is_empty() { &details.page } else { &details.section };
        let group = entry.values.groups.iter().find(|group| group.id == *section)
            .map(|group| group.title.clone())
            .or_else(|| (!details.page.is_empty() && section == &details.page && !details.page.contains(['/', '\\', ':']))
                .then(|| Words::new(section.clone(), section.clone())));
        let duplicate = entry.settings.iter().any(|other| other.key != key
            && (other.title.zh == field.title.zh || other.title.en == field.title.en));
        Some(Rc::new(Self {
            read, owner: entry.values.read_owner.clone(), runtime: runtime(known, owner),
            field: field.title.clone(), group, duplicate,
        }))
    }

    pub(super) fn origin(&self, id: &str, lang: Lang) -> String {
        let owner = plugin(id).unwrap_or_default();
        self.runtime.map_or_else(|| owner.to_owned(), |kind| format!("{owner} · {}", kind.text(lang)))
    }

    pub(super) fn title(&self, id: &str, lang: Lang, brief: bool) -> String {
        let title = spec::said(&self.field, lang);
        let group = self.group.as_ref().map(|group| format!("{} › ", spec::said(group, lang))).unwrap_or_default();
        let key = parts(id).map(|(_, key)| key).unwrap_or_default();
        if key.contains(['/', '\\', ':']) || key == title.as_ref() || brief && !self.duplicate && !title.is_empty() {
            format!("{group}{title}")
        } else {
            format!("{group}{title} · {key}")
        }
    }

    fn unavailable(&self, view: &FreshSettings, id: &str) -> Option<Word> {
        let Some((owner, key)) = parts(id) else { return Some(Word::RestoreMissing) };
        let Some(entry) = view.known.facts.entries.iter().find(|e| e.plugin == owner) else {
            return Some(Word::RestoreMissing);
        };
        let Some(field) = entry.settings.iter().find(|s| s.key == key) else {
            return Some(Word::RestoreMissing);
        };
        if !view.loaded || self.read != view.reading.get() || self.owner != entry.values.read_owner
            || self.runtime != runtime(&view.known, owner) || field.title != self.field || entry.values.failed
        {
            return Some(Word::RestoreUnmatched);
        }
        if !entry.editable(field) || view.panels.index.changed_target(id) != pages::field_of(id) {
            return Some(Word::SidebarDisabled);
        }
        None
    }
}

pub(super) struct Detail {
    pub id: SharedString,
    label: Option<Rc<Label>>,
    pub status: Word,
    pub title: String,
    pub origin: String,
    pub reason: String,
    pub available: bool,
}

impl Detail {
    fn new(
        view: &FreshSettings, id: &SharedString, label: Option<&Rc<Label>>, status: Word, reason: Option<Word>,
    ) -> Self {
        let lang = view.panels.lang;
        let missing = label.map_or(Some(Word::RestoreMissing), |label| label.unavailable(view, id));
        let reason = missing.or(reason).map_or_else(String::new, |why| why.text(lang).to_owned());
        let (origin, title) = match label {
            Some(label) => (label.origin(id, lang), label.title(id, lang, false)),
            None => (plugin(id).unwrap_or_default().to_owned(), Word::SidebarUnknown.text(lang).to_owned()),
        };
        Self {
            id: id.clone(), label: label.cloned(), status, title, origin, reason,
            available: missing.is_none() && status != Word::RestoreExpired,
        }
    }

    pub(super) fn matches(&self, other: &Self) -> bool {
        self.id == other.id && match (&self.label, &other.label) {
            (Some(a), Some(b)) => Rc::ptr_eq(a, b),
            (None, None) => self.status == other.status,
            _ => false,
        }
    }

    pub(super) fn can_visit(&self, view: &FreshSettings) -> bool {
        self.available && self.label.as_ref().is_some_and(|label| label.unavailable(view, &self.id).is_none())
    }

    pub(super) fn rows(view: &FreshSettings) -> Vec<Self> {
        let restore = &view.panels.restore;
        let mut rows = Vec::new();
        for target in &restore.past.plugins {
            rows.push(Self::new(view, &target.row.id, target.label.as_ref(), Word::RestoreAvailable, None));
        }
        for issue in &restore.report.issues {
            if plugin(&issue.id).is_none() { continue; }
            let issue = Self::new(view, &issue.id, issue.label.as_ref(), issue.status, Some(issue.reason));
            if restore.report.undo && issue.status == Word::RestoreMissed
                && let Some(saved) = rows.iter_mut().find(|row| row.status == Word::RestoreAvailable && row.matches(&issue))
            {
                saved.reason = format!("{} · {}", issue.status.text(view.panels.lang), issue.reason);
            } else {
                rows.push(issue);
            }
        }
        rows
    }

    pub(super) fn name(&self, lang: Lang) -> String {
        [self.status.text(lang), &self.origin, &self.title, &self.reason].into_iter()
            .filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
    }
}
