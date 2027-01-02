mod desktop;
mod keys;
mod tail;

use std::{
    cell::{Cell, RefCell},
    collections::{BTreeMap, HashMap, HashSet, VecDeque},
    rc::Rc,
    sync::Arc,
};

use app_kit::{Lang, form::Value, side_nav::NavSection};
use gpui::{Context, SharedString, WeakFocusHandle, Window};

use super::{Before, FreshSettings, Known, Panel, Panels, Word, docks, gestures, pages};
use crate::{
    PluginSnapshot,
    fresh::{general::Change as GeneralChange, kept::Widgets, plugin_edit::{State, sidebar::{Row, Trouble}}, try_update::TryUpdate, undo::UndoOf},
};

type Latest = HashMap<String, PluginSnapshot>;
type Change = (SharedString, [Value; 2]);

#[derive(Default)]
pub(super) struct Restore {
    pub(super) revision: usize,
    pub(super) pressed: Rc<Cell<Option<usize>>>,
    read: u64,
    operation: usize,
    layer: RefCell<Option<WeakFocusHandle>>,
    details: Option<gpui::Entity<tail::Details>>,
    held: BTreeMap<String, Word>,
    rows: HashMap<SharedString, Result<Rc<Row>, Word>>,
    keys: keys::Rows,
    run: Option<Batch>,
    past: Past,
    report: Report,
}

#[derive(Default)]
struct Past {
    host: Vec<(SharedString, Before)>,
    lock: Option<desktop::Lock>,
    plugins: Vec<Target>,
    keys: Vec<keys::Request>,
    latest: Latest,
}

impl Past {
    fn count(&self) -> usize {
        self.plugins.len() + self.host.len() + self.keys.len() + usize::from(self.lock.is_some())
    }

    fn check(&mut self, known: &Known, read: u64, report: &mut Report) {
        if let Some(lock) = self.lock.take_if(|lock| !lock.current(known, read)) {
            let reason = if lock.read != read { Word::RestoreExpired } else { Word::GeneralUndoExpired };
            report.expire_lock(lock, reason);
        }
        self.keys.retain(|request| request.check_saved(known, report));
        self.plugins.retain(|target| {
            let row = &target.row;
            let valid = self.latest.get(row.plugin()).is_some_and(|latest| row.current(known, read, latest));
            if !valid {
                report.expired += 1;
                report.issues.push(Issue {
                    id: row.id.clone(), label: target.label.clone(),
                    status: Word::RestoreExpired, reason: Word::SidebarChanged,
                });
            }
            valid
        });
        self.latest.retain(|plugin, _| self.plugins.iter().any(|target| target.row.plugin() == plugin));
    }
}

#[derive(Clone)]
struct Target {
    row: Rc<Row>,
    label: Option<Rc<tail::Label>>,
}

struct Issue {
    id: SharedString,
    label: Option<Rc<tail::Label>>,
    status: Word,
    reason: Word,
}

#[derive(Default)]
struct Report {
    undo: bool,
    done: usize,
    skipped: usize,
    unconfirmed: usize,
    expired: usize,
    issues: Vec<Issue>,
}

impl Report {
    fn miss(&mut self, id: SharedString, trouble: Trouble) {
        self.record(id, None, trouble);
    }

    fn record(&mut self, id: SharedString, label: Option<Rc<tail::Label>>, trouble: Trouble) {
        let (status, reason) = match trouble {
            Trouble::Skip(reason) => {
                self.skipped += 1;
                (Word::RestoreMissed, reason)
            }
            Trouble::Unconfirmed => {
                self.unconfirmed += 1;
                (Word::RestoreUnconfirmed, Word::SidebarCheck)
            }
        };
        self.issues.push(Issue { id, label, status, reason });
    }
}

#[derive(Default)]
struct Queue {
    fields: VecDeque<Target>,
    widgets: VecDeque<(SharedString, Box<Widgets>)>,
    lock: Option<desktop::Lock>,
    general: Vec<GeneralChange>,
    keys: Vec<keys::Request>,
}

impl Queue {
    fn len(&self) -> usize {
        self.fields.len() + self.widgets.len() + self.keys.len() + usize::from(self.lock.is_some()) + self.general.len()
    }

    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Default)]
struct Batch {
    read: u64,
    queue: Queue,
    active: Arc<()>,
    sending: bool,
    host: Vec<(SharedString, Vec<Change>)>,
    back: Vec<(SharedString, Before)>,
    saved: Past,
    report: Report,
}

impl Batch {
    fn miss(&mut self, target: Target, trouble: Trouble) {
        self.report.record(target.row.id.clone(), target.label.clone(), trouble);
        if self.report.undo && matches!(trouble, Trouble::Skip(
            Word::SavingSetting | Word::PluginEditBusy | Word::PluginEditDraft
        )) {
            self.saved.plugins.push(target);
        }
    }
}

fn plugin(id: &str) -> Option<&str> {
    pages::plugin_of(pages::page_of(id))
}

impl Restore {
    pub(super) fn rebuild(
        &mut self, groups: &mut [NavSection], index: &pages::Index, known: &Known, lang: Lang,
    ) {
        self.revision += 1;
        self.past.check(known, self.read, &mut self.report);
        self.rows.clear();
        self.keys.rebuild(groups, index, known, lang);
        for group in groups {
            let Some(id) = group.items.first().and_then(|item| plugin(&item.id)) else { continue };
            let title = known.facts.card(id).map(|card| {
                let runtime = match card.runtime {
                    fuyu_api::PluginRuntime::Rust => Word::RustPlugin,
                    fuyu_api::PluginRuntime::Node => Word::NodePlugin,
                };
                let name = crate::spec::said(&card.title, lang);
                let short = known.facts.told_apart(card, lang);
                let kind = runtime.text(lang);
                match short {
                    Some(author) if author.chars().count() <= 10 => format!("{author} · {kind} · {name} · {id}"),
                    _ if name.chars().count() <= 8 => format!("{name} · {kind} · {id}"),
                    _ => format!("{id} · {kind} · {name}"),
                }
            });
            group.title = title.unwrap_or_else(|| format!("{id} · {}", group.title)).into();
            let mut seen = HashSet::new();
            let duplicates: HashSet<_> = group.items.iter()
                .filter(|item| !seen.insert(item.label.clone())).map(|item| item.label.clone()).collect();
            for item in &mut group.items {
                if duplicates.contains(&item.label) && let Some(key) = pages::field_of(&item.id)
                    && let Some((_, name)) = crate::spec::parts(key) {
                    item.label = format!("{name} · {}", item.label).into();
                }
                self.rows.insert(item.id.clone(), Row::capture(known, index, &item.id, self.read).map(Rc::new));
            }
        }
    }

    pub(super) fn blocked(&self, id: &str) -> Option<Word> {
        if keys::handles(id) {
            return self.keys.get(id).err();
        }
        let owner = plugin(id)?;
        if let Some(why) = self.held.get(owner) { return Some(*why); }
        match self.rows.get(id) {
            Some(Ok(_)) => None,
            Some(Err(reason)) => Some(*reason),
            None => Some(Word::SidebarUnknown),
        }
    }

    pub(super) fn has_issues(&self) -> bool {
        !self.report.issues.is_empty()
    }

    pub(super) fn typing(&self) -> bool {
        self.held.values().any(|why| *why == Word::PluginEditDraft)
    }

    pub(super) fn busy(&self) -> bool {
        self.run.is_some()
    }

    pub(super) fn waiting_general(&mut self) -> Option<&mut Vec<GeneralChange>> {
        Some(&mut self.run.as_mut()?.queue.general)
    }

    pub(super) fn leave(&mut self) {
        self.revision += 1;
        self.operation += 1;
        self.run = None;
        *self.layer.get_mut() = None;
        self.details = None;
        self.past = Past::default();
        self.report = Report::default();
    }
}

impl Panels {
    pub(in crate::fresh) fn sync_plugin_inputs(&mut self, edits: &State) -> bool {
        let (read, held) = edits.sidebar_inputs();
        let restore = &mut self.restore;
        if restore.read == read && restore.held == held {
            return false;
        }
        restore.revision += 1;
        restore.read = read;
        restore.held = held;
        true
    }

    pub(in crate::fresh) fn is_restoring(&self) -> bool {
        self.panel == Panel::Changed && self.restore.run.is_none() && self.restore.past.count() > 0
    }

    fn listed(&self, id: &str) -> bool {
        self.index.can_restore(id) && self.changes.iter().flat_map(|group| &group.items).any(|row| row.id == id)
    }

    fn allowed(&self, id: &str) -> bool {
        self.index.can_restore(id) && self.restore.blocked(id).is_none()
            && !gestures::in_sidebar(id) && !docks::in_sidebar(id)
    }
}

impl FreshSettings {
    fn collect_sidebar(&self, batch: &mut Batch, target: Target) {
        let row = &target.row;
        let undo = batch.report.undo;
        let latest = batch.saved.latest.get(row.plugin());
        let checked = if undo && latest.is_none() || !undo && !self.panels.listed(&row.id) {
            Err(Word::SidebarChanged)
        } else {
            self.check_sidebar(row, latest, undo)
        };
        match checked {
            Ok(()) => batch.queue.fields.push_back(target),
            Err(why) => batch.miss(target, Trouble::Skip(why)),
        }
    }

    pub(super) fn restore(
        &mut self, revision: usize, ids: Vec<SharedString>, window: &mut Window, cx: &mut Context<Self>,
    ) {
        let restore = &self.panels.restore;
        if self.panels.panel != Panel::Changed || restore.run.is_some() { return; }
        let mut batch = Batch { read: restore.read, ..Batch::default() };
        for id in ids {
            if gestures::in_sidebar(&id) || docks::in_sidebar(&id) { continue; }
            if revision != restore.revision || !self.panels.listed(&id) {
                batch.report.miss(id, Trouble::Skip(Word::SidebarChanged));
            } else if desktop::handles(&id) {
                batch.collect_lock(self, id);
            } else if keys::handles(&id) {
                match restore.keys.get(&id) {
                    Ok(request) => batch.queue.keys.push(request.clone()),
                    Err(reason) => batch.report.miss(id, Trouble::Skip(reason)),
                }
            } else if plugin(&id).is_some() {
                match restore.rows.get(&id) {
                    Some(Ok(row)) => {
                        let label = tail::Label::capture(&self.known, &id, restore.read);
                        self.collect_sidebar(&mut batch, Target { row: row.clone(), label });
                    }
                    _ => {
                        let reason = restore.blocked(&id).unwrap_or(Word::SidebarUnknown);
                        batch.report.miss(id, Trouble::Skip(reason));
                    }
                }
            } else {
                let initial = self.panels.index.usual(&id);
                batch.host.push((id, initial));
            }
        }
        self.start_restore(batch, window, cx);
    }

    fn undo_restore(&mut self, revision: usize, window: &mut Window, cx: &mut Context<Self>) {
        if revision != self.panels.restore.revision || !self.panels.list.is_restoring()
            || self.panels.list.busy() || self.asking_quit
        {
            return;
        }
        let Past { host, plugins, keys, latest, lock } = std::mem::take(&mut self.panels.restore.past);
        let mut back = Vec::new();
        let mut widgets = VecDeque::new();
        for (key, before) in host.into_iter().rev() {
            if docks::handles(&key) { continue; }
            match before {
                Before::Widgets(saved) => widgets.push_back((key, saved)),
                other => back.push((key, other)),
            }
        }
        back.reverse();
        let mut batch = Batch {
            read: self.panels.restore.read, back, saved: Past { latest, ..Past::default() },
            report: Report { undo: true, ..Report::default() }, ..Batch::default()
        };
        batch.queue.widgets = widgets;
        for row in plugins.into_iter().rev() {
            self.collect_sidebar(&mut batch, row);
        }
        batch.queue.lock = lock;
        batch.queue.keys.extend(keys.into_iter().rev());
        if !self.panels.is_restoring() {
            self.cannot_undo(UndoOf::Restore);
        }
        self.start_restore(batch, window, cx);
    }

    fn start_restore(&mut self, batch: Batch, window: &mut Window, cx: &mut Context<Self>) {
        self.panels.restore.revision += 1;
        self.panels.restore.operation += 1;
        self.panels.restore.details = None;
        self.panels.restore.past = Past::default();
        if batch.queue.is_empty() {
            self.finish_restore(batch, window, cx);
        } else {
            self.panels.restore.run = Some(batch);
            self.wait_to_restore(window, cx);
            cx.notify();
        }
    }

    fn wait_to_restore(&self, window: &mut Window, cx: &mut Context<Self>) {
        let operation = self.panels.restore.operation;
        let (writing, looking) = (self.writing.clone(), self.panels.reindexing());
        cx.spawn_in(window, async move |this, cx| {
            writing.await;
            if let Some(looking) = looking {
                looking.await;
            }
            this.try_update_in(cx, |this, window, cx| {
                if this.panels.restore.operation == operation {
                    this.restore_next(window, cx);
                }
            });
        }).detach();
    }

    fn restore_next(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.writing.peek().is_none() || self.panels.reindexing().is_some() {
            self.wait_to_restore(window, cx);
            return;
        }
        let Some(mut batch) = self.panels.restore.run.take() else { return };
        while let Some(target) = batch.queue.fields.pop_front() {
            let row = &target.row;
            let undo = batch.report.undo;
            if !undo && !self.panels.listed(&row.id) {
                batch.miss(target, Trouble::Skip(Word::SidebarDisabled));
                continue;
            }
            let latest = batch.saved.latest.get(row.plugin());
            let operation = self.panels.restore.operation;
            let sent = target.clone();
            let result = self.save_sidebar(row, latest, undo, move |this, result, window, cx| {
                if this.panels.restore.operation != operation { return; }
                let Some(mut batch) = this.panels.restore.run.take() else { return };
                batch.sending = false;
                match result {
                    Ok(snapshot) => {
                        batch.saved.latest.insert(sent.row.plugin().to_owned(), snapshot);
                        if !undo { batch.saved.plugins.push(sent); }
                        batch.report.done += 1;
                    }
                    Err(why) => batch.miss(sent, why),
                }
                this.continue_restore(batch, window, cx);
            }, window, cx);
            match result {
                Err(why) => batch.miss(target, Trouble::Skip(why)),
                Ok(()) => {
                    batch.sending = true;
                    self.panels.restore.run = Some(batch);
                    return;
                }
            }
        }
        while let Some((key, widgets)) = batch.queue.widgets.pop_front() {
            let Some(write) = self.known.put_widgets(&key, &widgets) else {
                batch.report.done += 1;
                continue;
            };
            let operation = self.panels.restore.operation;
            self.changes += 1;
            self.problem = None;
            self.save(
                write,
                move |this, result, window, cx| {
                    let ok = match result {
                        Ok(None) => true,
                        Ok(Some(aside)) => {
                            this.say_problem(Word::SetAside, &aside.display().to_string(), cx);
                            true
                        }
                        Err(why) => {
                            this.say_problem(Word::NotSaved, &why, cx);
                            false
                        }
                    };
                    this.reload(cx);
                    if this.panels.restore.operation != operation { return; }
                    let Some(mut batch) = this.panels.restore.run.take() else { return };
                    batch.sending = false;
                    if ok {
                        batch.report.done += 1;
                    } else {
                        batch.saved.host.push((key, Before::Widgets(widgets)));
                    }
                    this.continue_restore(batch, window, cx);
                },
                window,
                cx,
            );
            self.fill(window, cx);
            batch.sending = true;
            self.panels.restore.run = Some(batch);
            return;
        }
        if let Some(lock) = batch.queue.lock.take() {
            if lock.ready(self, &batch, window) {
                self.send_sidebar_lock(batch, lock, window, cx);
                return;
            }
            batch.miss_lock(lock);
        }
        self.resume_sidebar_general(batch.read, std::mem::take(&mut batch.queue.general), window, cx);
        if batch.queue.keys.is_empty() {
            self.finish_restore(batch, window, cx);
        } else if self.panels.list.busy() {
            self.panels.restore.run = Some(batch);
            self.wait_to_restore(window, cx);
        } else {
            self.send_sidebar_keys(batch, window, cx);
        }
    }

    fn continue_restore(&mut self, batch: Batch, window: &mut Window, cx: &mut Context<Self>) {
        if batch.queue.is_empty() {
            self.finish_restore(batch, window, cx);
        } else {
            self.panels.restore.run = Some(batch);
            self.wait_to_restore(window, cx);
            cx.notify();
        }
    }

    pub(in crate::fresh) fn restore_show(&mut self, value: &Value, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Value::Flag(on) = *value else { return false };
        if self.known.visibility_error.is_some() {
            return false;
        }
        let from = !self.known.island_off;
        if from == on {
            return false;
        }
        self.known.island_off = !on;
        self.tell(move |source| match source.set_island_shown_from(from, on) {
            crate::GeneralSave::Saved => Ok(None),
            crate::GeneralSave::Changed(_) => Err("conflict".to_owned()),
            crate::GeneralSave::Unread | crate::GeneralSave::Failed(_) => Err(String::new()),
        }, window, cx);
        true
    }

    fn finish_restore(&mut self, mut batch: Batch, window: &mut Window, cx: &mut Context<Self>) {
        let has_host = !batch.host.is_empty() || !batch.back.is_empty();
        let changed = batch.read != self.panels.restore.read;
        for (id, initial) in batch.host {
            if changed || !self.panels.listed(&id) || initial != self.panels.index.usual(&id) {
                batch.report.miss(id, Trouble::Skip(Word::SidebarChanged));
                continue;
            }
            let mut missed = false;
            for (key, [usual, now]) in initial {
                if gestures::handles(&key) || docks::handles(&key) { continue; }
                let is_bar = pages::is_on_bar(&key);
                if is_bar && batch.saved.host.iter().any(|(key, _)| pages::is_on_bar(key)) {
                    continue;
                }
                let Some(before) = self.before(&key, Some(now)) else {
                    missed = true;
                    continue;
                };
                let kept = if is_bar {
                    self.return_to(&key, Before::Bar(Vec::new()), window, cx)
                } else {
                    self.topic_change(&key, &usual, window, cx)
                };
                if kept {
                    batch.saved.host.push((key, before));
                    batch.report.done += 1;
                } else {
                    missed = true;
                }
            }
            if missed {
                batch.report.miss(id, Trouble::Skip(Word::SidebarChanged));
            }
        }
        for (key, before) in batch.back.into_iter().rev() {
            if docks::handles(&key) { continue; }
            let undone = self.return_to(&key, before, window, cx);
            if undone {
                batch.report.done += 1;
            } else {
                batch.report.miss(key, Trouble::Skip(Word::SidebarChanged));
            }
        }
        batch.saved.check(&self.known, self.panels.restore.read, &mut batch.report);
        if batch.report.undo {
            batch.saved.plugins.reverse();
            batch.saved.keys.reverse();
            batch.saved.host.reverse();
        }
        if batch.saved.count() > 0 {
            self.panels.restore.past = batch.saved;
            self.can_undo(UndoOf::Restore);
        }
        self.panels.restore.report = batch.report;
        self.panels.restore.revision += 1;
        if has_host { self.reload(cx); }
        cx.notify();
    }
}
