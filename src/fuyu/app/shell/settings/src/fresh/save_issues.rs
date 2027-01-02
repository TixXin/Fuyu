mod copy;
mod dock;
mod focus;
mod gesture;
mod keep;
mod notice;
mod panel;
mod refresh;
mod turn;

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::Instant,
};

use gpui::{Context, FocusHandle, Task, Window};

use super::{
    FreshSettings,
    general::{Change, SHOW, Setting},
    known::Known,
};
use crate::{
    AtLogin, SaveId, SaveIssue, SaveIssues, SaveOutcome, SaveRequest, SaveSnapshot, SaveTarget,
    SaveWindow, Word, language, pages::GENERAL, startup,
};

const PER_PAGE: usize = 2;

fn field(target: &SaveTarget) -> Option<&'static str> {
    match target {
        SaveTarget::Language { .. } => Some(language::KEY),
        SaveTarget::IslandShown { .. } => Some(SHOW),
        SaveTarget::AtLogin => Some(startup::KEY),
        SaveTarget::Turn(change) => Some(change.field.key()),
        SaveTarget::Gesture(change) => Some(change.field.key()),
        _ => None,
    }
}

fn wheel_key(target: &SaveTarget) -> Option<&'static str> {
    match target {
        SaveTarget::WheelSwitch => Some("island/wheel_switch"),
        SaveTarget::WheelModifier => Some("island/wheel_modifier"),
        _ => None,
    }
}

fn pending(shown: &SaveSnapshot, key: &str) -> bool {
    shown.omitted_pending > 0 || shown.entries.iter().any(|entry| {
        entry.outcome.is_none() && field(&entry.target).or_else(|| notice::key(&entry.target)) == Some(key)
    })
}

fn attention(entry: &&SaveIssue) -> bool {
    entry.outcome.map_or_else(|| {
        entry.notice().is_some() || entry.turn().is_some() || entry.dock().is_some() || entry.gesture().is_some()
    }, SaveOutcome::needs_attention)
}

pub(super) struct Review {
    log: SaveIssues,
    owner: SaveWindow,
    shown: Arc<SaveSnapshot>,
    completed: u64,
    refreshing: Option<Task<()>>,
    turns: turn::Readings,
    docks: dock::Readings,
    gestures: gesture::Readings,
    local: HashMap<&'static str, (SaveId, Change)>,
    pub(super) login_warning: Option<(SaveId, Option<Setting>, Word)>,
    changed: HashSet<u64>,
    checking: bool,
    keeping: Option<keep::Pending>,
    feedback: HashMap<u64, keep::Problem>,
    generation: u64,
    open: bool,
    done: bool,
    start: usize,
    entry: FocusHandle,
    heading: FocusHandle,
    previous: FocusHandle,
    next: FocusHandle,
    reload: FocusHandle,
    omitted: FocusHandle,
    rows: Vec<focus::Row>,
    last: Option<Instant>,
    _watch: Task<()>,
}

impl Review {
    pub(super) fn register(&mut self, change: Change, retry: Option<&SaveId>, replacing: Option<&SaveId>) -> Option<SaveRequest> {
        let target = change.target()?;
        let key = change.to.key();
        let request = if let Some(id) = retry {
            if !self.open || self.checking || self.changed.contains(&id.number()) {
                return None;
            }
            let entry = self.shown.entries.iter().find(|entry| &entry.id == id)?;
            if entry.target != target || pending(&self.shown, key) {
                return None;
            }
            self.owner.claim_retry(&self.shown, id)?.1
        } else {
            let shown = self.log.view();
            if let Some(previous) = replacing {
                if target != SaveTarget::AtLogin || shown.omitted_pending > 0
                    || !self.current(previous, change)
                {
                    return None;
                }
            } else if pending(&shown, key) {
                return None;
            }
            match change.to {
                Setting::Login(AtLogin::On) => self.owner.begin_login(true),
                Setting::Login(AtLogin::Off) => self.owner.begin_login(false),
                Setting::Login(_) => return None,
                _ => self.owner.begin(target),
            }
        };
        self.local.insert(key, (request.id(), change));
        Some(request)
    }

    pub(super) fn current(&self, id: &SaveId, change: Change) -> bool {
        if id.window() != self.owner.generation() {
            return false;
        }
        let snapshot = self.log.view();
        let latest = snapshot.entries.iter().rev().find(|entry| field(&entry.target) == Some(change.to.key()));
        latest.is_some_and(|entry| entry.id == *id && entry.outcome == id.completion().map(|(_, result)| result))
    }

    fn change(&self, entry: &SaveIssue) -> Option<Change> {
        let key = field(&entry.target)?;
        if let Some((id, change)) = self.local.get(key) && *id == entry.id {
            return Some(*change);
        }
        let (from, to) = match entry.target {
            SaveTarget::Language { original, proposed } => (Setting::Language(original), Setting::Language(proposed)),
            SaveTarget::IslandShown { original, proposed } => (Setting::Show(original), Setting::Show(proposed)),
            _ => return None,
        };
        Some(Change { from, to, undo: false })
    }

    fn value(&self, entry: &SaveIssue, known: &Known) -> Option<Setting> {
        if self.checking {
            return None;
        }
        match entry.target {
            SaveTarget::AtLogin => known.facts.at_login.map(Setting::Login),
            _ => self.change(entry)?.from.current(known),
        }
    }

    fn retry(&self, entry: &SaveIssue, known: &Known) -> Option<Change> {
        if self.checking || entry.outcome != Some(SaveOutcome::NotWritten)
            || self.changed.contains(&entry.id.number())
        {
            return None;
        }
        let change = self.change(entry)?;
        if matches!(change.to, Setting::Login(_)) || change.to == change.from
            || pending(&self.shown, change.to.key()) || change.from.current(known) != Some(change.from)
            || self.log.retry_target(&entry.id).as_ref() != Some(&entry.target)
        {
            return None;
        }
        Some(change)
    }

    pub(super) fn read(&mut self, known: &Known) {
        self.refreshing = None;
        self.feedback.retain(|_, problem| problem.current(known));
        self.checked_keep(known);
        self.login_warning.take_if(|(_, value, _)| *value != known.facts.at_login.map(Setting::Login));
        for entry in self.shown.entries.iter().filter(attention) {
            if let Some(change) = self.change(entry) && change.from.current(known) != Some(change.from) {
                self.changed.insert(entry.id.number());
            }
        }
    }

    fn waiting(&self) -> HashSet<&'static str> {
        [language::KEY, SHOW, startup::KEY].into_iter().filter(|key| pending(&self.shown, key)).collect()
    }

    fn update(&mut self, shown: Arc<SaveSnapshot>, reloading: bool, window: &mut Window, cx: &mut Context<FreshSettings>) {
        if Arc::ptr_eq(&self.shown, &shown) {
            return;
        }
        self.list_changed(&shown);
        self.follow(&shown, reloading, window, cx);
        self.changed.retain(|number| shown.entries.iter().any(|entry| entry.id.number() == *number));
        self.feedback.retain(|number, _| shown.entries.iter().any(|entry| entry.id.number() == *number));
        self.local.retain(|_, (id, _)| shown.entries.iter().any(|entry| *id == entry.id));
        self.shown = shown;
        if !self.rows.is_empty() || self.shown.omitted > 0 {
            self.done = false;
        } else if self.open && self.shown.omitted_pending == 0 && self.shown.entries.iter().all(|e| e.outcome.is_some()) {
            self.open = false;
            self.done = true;
            self.last = Some(Instant::now());
        }
    }
}

impl FreshSettings {
    pub(super) fn observe_saves(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(log) = self.source.save_issues() else { return };
        self.watch_saves(log, window, cx);
    }

    fn watch_saves(&mut self, log: SaveIssues, window: &mut Window, cx: &mut Context<Self>) {
        let owner = log.window();
        let (initial, mut changes) = log.subscribe();
        let shown = changes.view();
        let (completed, _) = changes.other_revisions();
        let watch = cx.spawn_in(window, async move |this, cx| {
            let mut revision = initial.revision;
            while let Some(snapshot) = changes.changed().await {
                if snapshot.revision <= revision {
                    continue;
                }
                let previous = revision;
                revision = snapshot.revision;
                let shown = changes.view();
                let (completed, reload) = changes.other_revisions();
                if this.update_in(cx, |this, window, cx| {
                    let Some(review) = &mut this.issues else { return };
                    let refresh = review.refresh_with_notices(&shown, completed, reload, &this.at);
                    let incoming = review.incoming_turn(&shown, previous);
                    let gesture_arrived = review.incoming_gesture(&shown, previous);
                    let dock_arrived = this.at == crate::WINGS && shown.entries.iter().any(|entry| {
                        entry.dock().is_some() && entry.id.window() != review.owner.generation()
                            && entry.id.completion().is_some_and(|(revision, _)| revision > previous)
                    });
                    let ordinary = |entry: &&SaveIssue| entry.turn().is_none() && entry.dock().is_none() && entry.gesture().is_none();
                    let other_changes = review.shown.entries.iter().filter(ordinary)
                        .ne(shown.entries.iter().filter(ordinary));
                    review.completed = completed;
                    let interrupted = review.turns.pending_recheck();
                    review.update(shown, !matches!(refresh, refresh::Refresh::None), window, cx);
                    let waiting = review.waiting();
                    let update_general = other_changes || this.general.outstanding != waiting;
                    this.general.outstanding = waiting;
                    this.turn_list_changed(incoming, window, cx);
                    if let Some(id) = interrupted && let Some(review) = &mut this.issues
                        && review.open && review.shown.entries.iter().filter(attention).any(|entry| entry.id == id)
                    {
                        review.turns.mark_changed(id);
                    }
                    this.refresh_saves(refresh, window, cx);
                    if dock_arrived && !this.form.read(cx).is_searching()
                        && matches!(app_kit::input::editor_focus(window, cx), app_kit::input::EditorFocus::Floor | app_kit::input::EditorFocus::Control)
                    {
                        this.reload(cx);
                    }
                    this.read_docks(None, window, cx);
                    this.gesture_list_changed(gesture_arrived, window, cx);
                    if this.at == GENERAL && update_general {
                        this.fill(window, cx);
                    }
                    cx.notify();
                }).is_err() {
                    break;
                }
            }
        });
        let entry = cx.focus_handle();
        self._heard.push(cx.on_focus_out(&entry, window, |this, _, _, cx| {
            if this.issues.as_ref().is_some_and(|review| review.done) {
                this.close_review(cx);
            }
        }));
        let rows = focus::rows(&shown, &[], cx);
        let review = Review {
            log,
            owner,
            shown,
            completed,
            refreshing: None,
            turns: turn::Readings::default(),
            docks: dock::Readings::default(),
            gestures: gesture::Readings::default(),
            local: HashMap::new(),
            login_warning: None,
            changed: HashSet::new(),
            checking: true,
            keeping: None,
            feedback: HashMap::new(),
            generation: 0,
            open: false,
            done: false,
            start: 0,
            entry,
            heading: cx.focus_handle(),
            previous: cx.focus_handle(),
            next: cx.focus_handle(),
            reload: cx.focus_handle(),
            omitted: cx.focus_handle(),
            rows,
            last: None,
            _watch: watch,
        };
        self.general.outstanding = review.waiting();
        self.issues = Some(review);
    }

    pub(super) fn close_review(&mut self, cx: &mut Context<Self>) {
        self.general.dismiss_login();
        if let Some(review) = &mut self.issues {
            review.open = false;
            review.done = false;
            review.start = 0;
            review.turns = turn::Readings::default();
            review.docks = dock::Readings::default();
            review.gestures = gesture::Readings::default();
            review.cancel_keep();
            cx.notify();
        }
    }
}
