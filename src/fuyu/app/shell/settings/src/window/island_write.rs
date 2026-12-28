use std::{
    collections::{BTreeMap, HashMap, HashSet},
    mem,
    path::PathBuf,
    sync::{
        Arc, OnceLock,
        atomic::{AtomicU64, Ordering},
    },
};

use app_kit::{Lang, form::{Control, Field, Value}};
use app_shell_core::settings::IslandSettings;
use gpui::{Context, SharedString, Task, Window};
use serde_json::Value as Json;

use super::{SettingsWindow, Work};
use crate::{
    Facts, IslandEdit, IslandError, IslandFailures, IslandSnapshot, Word,
    desk::island_edit::Failure, island, pages, row,
};

type Ticket = Arc<OnceLock<Result<(), Arc<Failure>>>>;

#[derive(Default)]
pub(super) struct Edits {
    raw: Option<Result<Json, IslandError>>,
    slots: HashMap<Vec<String>, Ticket>,
    last: Option<Ticket>,
    failed: bool,
    mailbox: IslandFailures,
    listener: Option<Task<()>>,
    failures: BTreeMap<u64, Arc<Failure>>,
    displayed: Option<SharedString>,
}

pub(super) struct Pending {
    edit: Result<IslandEdit, IslandError>,
    prior: Vec<Ticket>,
    ticket: Ticket,
    number: u64,
    latest: Arc<AtomicU64>,
    latest_blocked: Arc<AtomicU64>,
    title: [String; 2],
    mailbox: Option<IslandFailures>,
}

pub(super) struct Reply {
    pending: Pending,
    result: Result<Option<PathBuf>, Arc<Failure>>,
}

impl Pending {
    pub(super) fn save(self, write: impl FnOnce(&IslandEdit) -> Result<Option<PathBuf>, IslandError>) -> Reply {
        let result = if self.prior.iter().any(|ticket| ticket.get().is_none()) {
            Err(self.failure(None))
        } else if let Some(first) = self.prior.iter()
            .filter_map(|ticket| ticket.get()?.as_ref().err())
            .min_by_key(|failure| failure.number())
        {
            first.block_edit(self.number, self.latest.clone(), self.title.clone(), self.latest_blocked.clone());
            Err(first.clone())
        } else {
            let saved = self.edit.as_ref().map_err(Clone::clone).and_then(write);
            self.latest.fetch_max(self.number, Ordering::Relaxed);
            saved.map_err(|error| self.failure(Some(error)))
        };
        let _ = self.ticket.set(result.as_ref().map(|_| ()).map_err(Arc::clone));
        Reply { pending: self, result }
    }

    fn failure(&self, error: Option<IslandError>) -> Arc<Failure> {
        Arc::new(Failure::new(self.number, self.latest.clone(), self.title.clone(), error))
    }
}

impl Drop for Reply {
    fn drop(&mut self) {
        if let Some(mailbox) = self.pending.mailbox.take() {
            mailbox.publish(self.result.as_ref().err().cloned());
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
            if path.starts_with("scenes.apps.action.") {
                field.title = row::say(("软件在前台时", "Foreground app behavior"), lang);
            } else if path.starts_with("scenes.apps.filled.") {
                field.title = row::say(("软件铺满屏幕时才贴边", "Tuck only when the app fills the screen"), lang);
            } else if ["bar_items.", "collapse_by_page.", "wing_page/"].iter().any(|prefix| path.starts_with(prefix)) {
                let group = row::say(part.title, lang);
                field.title = if field.title.trim().is_empty() || field.title.contains(['/', '\\', '#', '\n', '\r']) {
                    group
                } else {
                    format!("{group} · {}", field.title).into()
                };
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
        let title = [
            zh.as_ref().map_or_else(|| "岛屿设置".into(), |f| f.title.to_string()),
            en.as_ref().map_or_else(|| "Island setting".into(), |f| f.title.to_string()),
        ];
        let (number, latest, latest_blocked) = self.mailbox.begin_edit(key);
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
                if let Some(previous) = self.slots.get(&path)
                    && !prior.iter().any(|other| Arc::ptr_eq(other, previous))
                {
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
        Pending { edit, prior, ticket, number, latest, latest_blocked, title, mailbox: Some(self.mailbox.clone()) }
    }

    pub(super) fn closing(&mut self) {
        self.listener = None;
        if !self.failures.is_empty() {
            self.mailbox.publish(mem::take(&mut self.failures).into_values());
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
        self.island_edits.failures = mailbox.take();
        self.island_edits.mailbox = mailbox.clone();
        self.show_island_failures();
        self.island_edits.listener = Some(cx.spawn_in(window, async move |this, cx| {
            while changes.changed().await.is_ok() {
                if this.update_in(cx, |this, window, cx| {
                    Failure::extend(&mut this.island_edits.failures, mailbox.take().into_values());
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
        let edits = &mut self.island_edits;
        if edits.displayed.take().is_some_and(|text| self.problem.as_ref() == Some(&text)) {
            self.problem = None;
        }
        edits.failures.retain(|_, failure| failure.current());
        let only = edits.failures.len() == 1;
        let errors: Vec<_> = edits.failures.values().map(|f| f.message(self.lang, only))
            .filter(|message| !message.is_empty()).collect();
        if !errors.is_empty() {
            self.say_problem(Word::NotSaved, &errors.join(" / "));
            self.island_edits.displayed.clone_from(&self.problem);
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
                reply.result = Err(reply.pending.failure(Some(IslandError::Conflict)));
            }
            self.island = self.island_edits.loaded(snapshot).0;
            self.rebuild(window, cx);
        }
        self.plugin_views.options.written(reply.result.is_ok(), cx);
        self.island_edits.failed |= reply.result.is_err();
        if self.island_edits.last.is_none() && mem::take(&mut self.island_edits.failed) {
            self.plugin_views.options.reloaded(cx);
        }
        match &reply.result {
            Err(failure) => {
                Failure::extend(&mut self.island_edits.failures, [failure.clone()]);
            }
            Ok(Some(aside)) if reply.pending.latest.load(Ordering::Relaxed) == reply.pending.number => {
                self.say_problem(Word::SetAside, &aside.display().to_string());
            }
            Ok(_) => {}
        }
        self.show_island_failures();
        cx.notify();
    }
}

#[cfg(test)]
mod tests;
