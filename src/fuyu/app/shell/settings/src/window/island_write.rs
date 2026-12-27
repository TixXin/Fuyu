use std::{
    collections::{HashMap, HashSet},
    mem,
    path::PathBuf,
    sync::{Arc, OnceLock},
};

use app_kit::{Lang, form::{Control, Field, Value}};
use app_shell_core::settings::IslandSettings;
use gpui::{Context, Task, Window};
use serde_json::Value as Json;

use super::{SettingsWindow, Work};
use crate::{
    Facts, IslandEdit, IslandError, IslandFailures, IslandSnapshot, Source, Word,
    desk::island_edit::Failure, island, pages, row,
};

type Ticket = Arc<OnceLock<bool>>;

#[derive(Default)]
pub(super) struct Edits {
    raw: Option<Result<Json, IslandError>>,
    slots: HashMap<Vec<String>, Ticket>,
    last: Option<Ticket>,
    failed: bool,
    mailbox: Option<IslandFailures>,
    listener: Option<Task<()>>,
    here: Vec<Failure>,
    reopened: Vec<Failure>,
}

pub(super) struct Pending {
    edit: Result<IslandEdit, IslandError>,
    prior: Vec<Ticket>,
    ticket: Ticket,
    key: String,
    title: [String; 2],
    mailbox: Option<IslandFailures>,
}

pub(super) struct Reply {
    pending: Pending,
    result: Result<Option<PathBuf>, IslandError>,
}

impl Pending {
    pub(super) fn save(self, source: &dyn Source) -> Reply {
        let result = if self.prior.iter().all(|ticket| ticket.get() == Some(&true)) {
            self.edit.as_ref().map_err(Clone::clone).and_then(|edit| source.edit_island(edit))
        } else {
            Err(IslandError::Conflict)
        };
        let _ = self.ticket.set(result.is_ok());
        Reply { pending: self, result }
    }

    fn failure(&self, error: IslandError) -> Failure {
        Failure { key: self.key.clone(), title: self.title.clone(), error }
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(mailbox) = self.pending.mailbox.take() {
            let failures = self.result.as_ref().err().map(|e| self.pending.failure(e.clone()));
            mailbox.publish(failures.into_iter().collect());
        }
    }
}

fn field(shown: &IslandSettings, facts: &Facts, key: &str, lang: Lang) -> Option<Field> {
    let path = key.strip_prefix(row::PREFIX)?;
    let parts = || pages::all().flat_map(|page| page.parts);
    if let Some(part) = parts().find(|part| {
        part.items.iter().any(|item| matches!(item, row::Item::Row(r) if r.path == path))
    }) {
        return part.fields(shown, facts, lang).into_iter().find(|f| f.key == key);
    }
    parts().find_map(|part| {
        part.items.iter().find_map(|item| {
            let row::Item::Own(own) = item else { return None };
            let mut field = (own.fields)(shown, facts, lang).into_iter().find(|f| f.key == key)?;
            if ["bar_items.", "collapse_by_page.", "wing_page/"].iter().any(|prefix| path.starts_with(prefix)) {
                field.title = format!("{} · {}", row::say(part.title, lang), field.title).into();
            }
            Some(field)
        })
    })
}

fn accepts(field: &Field, value: &Value) -> bool {
    match (&field.control, value) {
        (Control::Slider { limits, .. }, Value::Number(n)) => n.is_finite()
            && ((limits.min..=limits.max).contains(n) || field.default.as_ref() == Some(value)),
        (Control::Choice { options, .. } | Control::Select { options, .. }, Value::Text(t)) => {
            options.iter().any(|opt| opt.id == *t)
        }
        (Control::Switches { options, least, .. }, Value::Many(ids)) => {
            ids.len() >= *least && ids.iter().collect::<HashSet<_>>().len() == ids.len()
                && ids.iter().all(|id| options.iter().any(|opt| opt.id == *id))
        }
        (Control::Multi { options, .. }, Value::Many(ids)) => {
            ids.iter().all(|id| options.iter().any(|opt| opt.id == *id))
        }
        (Control::Items { most, .. }, Value::Many(ids)) => ids.len() <= *most,
        (Control::Toggle(_), Value::Flag(_)) | (Control::Shortcut { .. }, Value::Text(_)) => true,
        _ => false,
    }
}

impl Edits {
    pub(super) fn loaded(&mut self, snapshot: IslandSnapshot) -> (IslandSettings, Option<String>) {
        self.raw = Some(snapshot.raw);
        self.slots.clear();
        self.last = None;
        (snapshot.shown, snapshot.trouble)
    }

    fn plan(
        &mut self,
        shown: &mut IslandSettings,
        facts: &Facts,
        key: &str,
        value: &Value,
        sides: [bool; 2],
    ) -> Pending {
        let zh = field(shown, facts, key, Lang::Zh);
        let en = field(shown, facts, key, Lang::En);
        let title = [zh.as_ref(), en.as_ref()].map(|field| {
            field.map_or_else(|| key.to_owned(), |f| f.title.to_string())
        });
        let ticket = Ticket::default();
        let mut prior = Vec::new();
        let edit = (|| {
            let raw = self.raw.as_mut().ok_or(IslandError::Unavailable)?
                .as_mut().map_err(|error| error.clone())?;
            let field = en.ok_or(IslandError::Conflict)?;
            if !accepts(&field, value) {
                return Err(IslandError::Invalid);
            }
            let mut proposed = shown.clone();
            if !island::store(&mut proposed, facts, key, value) {
                return Err(IslandError::Invalid);
            }
            let edit = IslandEdit::plan(raw, shown, &mut proposed, facts, key, value, sides)?;
            edit.apply(raw)?;
            for (path, changed) in edit.slots() {
                if let Some(previous) = self.slots.get(&path) {
                    prior.push(previous.clone());
                }
                if changed {
                    self.slots.insert(path, ticket.clone());
                }
            }
            *shown = proposed;
            Ok(edit)
        })();
        self.last = Some(ticket.clone());
        Pending { edit, prior, ticket, key: key.into(), title, mailbox: self.mailbox.clone() }
    }

    pub(super) fn dismiss(&mut self) {
        self.here.clear();
        self.reopened.clear();
    }

    pub(super) fn closing(&mut self) {
        self.listener = None;
        if let Some(mailbox) = &self.mailbox && !self.here.is_empty() {
            mailbox.publish(mem::take(&mut self.here));
        }
    }
}

impl SettingsWindow {
    pub(super) fn island_work(&mut self, key: &str, value: &Value) -> Work {
        self.half_typed.remove(key);
        let sides = [self.wings.left.on, self.wings.right.on];
        let pending = self.island_edits.plan(&mut self.island, &self.facts, key, value, sides);
        Work::Island(Box::new(pending))
    }

    pub(super) fn watch_island_writes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mailbox) = self.source.island_failures() else { return };
        let mut changes = mailbox.subscribe();
        self.island_edits.reopened = mailbox.take();
        self.island_edits.mailbox = Some(mailbox.clone());
        self.show_island_failures();
        self.island_edits.listener = Some(cx.spawn_in(window, async move |this, cx| {
            while changes.changed().await.is_ok() {
                if this.update_in(cx, |this, window, cx| {
                    this.island_edits.reopened.extend(mailbox.take());
                    if this.island_edits.last.is_none() {
                        this.island = this.island_edits.loaded(this.source.island_snapshot()).0;
                        this.rebuild(window, cx);
                    }
                    this.show_island_failures();
                    cx.notify();
                }).is_err() {
                    break;
                }
            }
        }));
    }

    pub(super) fn show_island_failures(&mut self) {
        let edits = &self.island_edits;
        let errors: Vec<_> = edits.reopened.iter().chain(&edits.here)
            .map(|f| f.message(self.lang)).collect();
        if !errors.is_empty() {
            self.say_problem(Word::NotSaved, &errors.join(" / "));
        }
    }

    pub(super) fn receive_island(&mut self, mut reply: Reply, window: &mut Window, cx: &mut Context<Self>) {
        reply.pending.mailbox = None;
        let last = self.island_edits.last.as_ref().is_some_and(|t| Arc::ptr_eq(t, &reply.pending.ticket));
        if last {
            let snapshot = self.source.island_snapshot();
            if reply.result.is_ok() && let Ok(edit) = &reply.pending.edit
                && !snapshot.raw.as_ref().is_ok_and(|raw| edit.current(raw))
            {
                reply.result = Err(IslandError::Conflict);
            }
            self.island = self.island_edits.loaded(snapshot).0;
            self.rebuild(window, cx);
        }
        self.plugin_views.options.written(reply.result.is_ok(), cx);
        self.island_edits.failed |= reply.result.is_err();
        if last && mem::take(&mut self.island_edits.failed) {
            self.plugin_views.options.reloaded(cx);
        }
        match &reply.result {
            Err(why) => {
                let errors = &mut self.island_edits.here;
                errors.retain(|other| other.key != reply.pending.key);
                errors.push(reply.pending.failure(why.clone()));
            }
            Ok(Some(aside)) => self.say_problem(Word::SetAside, &aside.display().to_string()),
            Ok(None) => {}
        }
        self.show_island_failures();
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
