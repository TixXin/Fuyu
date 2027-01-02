pub(crate) mod dock;
pub(crate) mod gesture;
mod notice;
mod plugin;
mod target;
mod turn;
#[cfg(test)]
mod tests;

use std::sync::{
    Arc, Mutex, MutexGuard, OnceLock, PoisonError, Weak,
    atomic::{AtomicBool, Ordering},
};

use app_shell_core::settings::Language;
use tokio::sync::watch;

use super::{Desk, LANGUAGE, general_edit};
pub use super::notice_edit::NoticeValue;
pub use notice::{NoticeAction, NoticeChange, NoticeCompletion, NoticeRecord, NoticeRequest};
pub use plugin::{PluginCompletion, PluginRequest, PluginSaveRecord};
pub use target::{LookField, PluginLocation, SaveTarget};
pub use turn::{TurnAction, TurnBusy, TurnChange, TurnField, TurnReceipt, TurnRequest, TurnValue};

#[derive(Debug)]
struct Completion {
    revision: u64,
    outcome: SaveOutcome,
    turn: Option<TurnReceipt>,
    dock: Option<dock::DockRecord>,
    gesture: Option<gesture::GestureStage>,
    notice: Option<NoticeCompletion>,
    plugin: Option<PluginCompletion>,
}

#[derive(Debug)]
struct Order {
    window: u64,
    number: u64,
    retry_field: Option<RetryField>,
    login_choice: Option<bool>,
    notice: Option<(NoticeAction, NoticeChange)>,
    plugin: Option<plugin::Installation>,
    superseded: AtomicBool,
    completion: OnceLock<Completion>,
}

#[derive(Clone, Debug)]
pub struct SaveId(Arc<Order>);

impl PartialEq for SaveId {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for SaveId {}

impl SaveId {
    pub fn window(&self) -> u64 {
        self.0.window
    }

    pub fn number(&self) -> u64 {
        self.0.number
    }

    pub fn completion(&self) -> Option<(u64, SaveOutcome)> {
        self.0.completion.get().map(|done| (done.revision, done.outcome))
    }

    pub(crate) fn login_choice(&self) -> Option<bool> {
        self.0.login_choice
    }

    pub(crate) fn superseded(&self) -> bool {
        self.0.superseded.load(Ordering::Relaxed)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SaveOutcome {
    NotWritten,
    NeedsCheck,
    Unknown,
    Saved,
    Cancelled,
}

impl SaveOutcome {
    pub fn needs_attention(self) -> bool {
        !matches!(self, Self::Saved | Self::Cancelled)
    }

    fn needs_reload(self) -> bool {
        matches!(self, Self::Saved | Self::NeedsCheck | Self::Unknown)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SaveIssue {
    pub id: SaveId,
    pub target: SaveTarget,
    pub outcome: Option<SaveOutcome>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SaveSnapshot {
    pub revision: u64,
    pub entries: Vec<SaveIssue>,
    pub omitted: u64,
    pub omitted_pending: u64,
}

impl SaveSnapshot {
    fn begin(&mut self, id: SaveId, target: SaveTarget) {
        for entry in &mut self.entries {
            if target.same_field(&entry.target) {
                entry.id.0.superseded.store(true, Ordering::Relaxed);
                if entry.outcome == Some(SaveOutcome::NotWritten)
                    && !matches!(target, SaveTarget::Turn(_) | SaveTarget::Dock(_) | SaveTarget::Gesture(_))
                {
                    entry.outcome = Some(SaveOutcome::NeedsCheck);
                }
            }
        }
        self.make_room();
        self.entries.push(SaveIssue { id, target, outcome: None });
    }

    fn make_room(&mut self) {
        if self.entries.len() < SaveIssues::LIMIT {
            return;
        }
        let index = self.entries.iter().position(|entry| entry.outcome.is_some_and(|done| !done.needs_attention()))
            .or_else(|| self.entries.iter().position(|entry| entry.outcome.is_none() && entry.id.superseded()))
            .or_else(|| self.entries.iter().position(|entry| entry.outcome.is_some()))
            .unwrap_or(0);
        let removed = self.entries.remove(index);
        match removed.outcome {
            None => self.omitted_pending += 1,
            Some(done) if done.needs_attention() => self.omitted += 1,
            Some(_) => {}
        }
    }

    fn finish(&mut self, id: &SaveId, outcome: SaveOutcome) {
        let Some(current) = self.entries.iter_mut().find(|entry| &entry.id == id) else {
            self.omitted_pending -= 1;
            if outcome.needs_attention() {
                self.omitted += 1;
            }
            return;
        };
        let superseded = id.superseded();
        current.outcome = Some(match outcome {
            SaveOutcome::NotWritten if current.dock().is_some() || current.gesture().is_some() => outcome,
            SaveOutcome::Saved | SaveOutcome::NotWritten if superseded && current.turn().is_none() => SaveOutcome::NeedsCheck,
            other => other,
        });
        if outcome != SaveOutcome::Cancelled && !superseded {
            let target = current.target.clone();
            self.entries.retain(|entry| {
                entry.outcome.is_none()
                    || entry.id.number() >= id.number()
                    || !target.same_field(&entry.target)
                    || matches!(target, SaveTarget::AtLogin | SaveTarget::Turn(_) | SaveTarget::Dock(_) | SaveTarget::Gesture(_))
                        && entry.outcome.is_some_and(SaveOutcome::needs_attention)
            });
        }
    }
}

#[derive(Clone, Default)]
struct View {
    snapshot: Arc<SaveSnapshot>,
    completed_revision: u64,
    reload_revision: u64,
    other_completed: u64,
    other_reload: u64,
}

#[derive(Clone, Copy, Debug)]
enum RetryField {
    Language,
    IslandShown,
}

#[derive(Default)]
struct RetryState {
    pending: u64,
    reload_revision: u64,
}

#[derive(Default)]
struct State {
    window: u64,
    number: u64,
    view: View,
    language: RetryState,
    island_shown: RetryState,
}

impl State {
    fn acknowledge(&mut self, id: &SaveId) -> bool {
        let entries = &self.view.snapshot.entries;
        let Some(index) = entries.iter().position(|entry| &entry.id == id && entry.outcome.is_some()) else {
            return false;
        };
        self.revise().entries.remove(index);
        true
    }

    fn revise(&mut self) -> &mut SaveSnapshot {
        let snapshot = Arc::make_mut(&mut self.view.snapshot);
        snapshot.revision += 1;
        snapshot
    }

    fn retry_state(&mut self, field: RetryField) -> &mut RetryState {
        match field {
            RetryField::Language => &mut self.language,
            RetryField::IslandShown => &mut self.island_shown,
        }
    }

    fn retry_target(&mut self, id: &SaveId) -> Option<SaveTarget> {
        let (revision, SaveOutcome::NotWritten) = id.completion()? else {
            return None;
        };
        let retry = self.retry_state(id.0.retry_field?);
        if retry.pending != 0 || retry.reload_revision > revision || id.superseded() {
            return None;
        }
        self.view.snapshot.entries.iter()
            .find(|entry| &entry.id == id && entry.outcome == Some(SaveOutcome::NotWritten))
            .map(|entry| entry.target.clone())
    }

    fn finish(
        &mut self,
        request: &mut SaveRequest,
        outcome: SaveOutcome,
        notice: Option<NoticeCompletion>,
        plugin: Option<PluginCompletion>,
    ) {
        let id = &request.id;
        let turn = request.turn;
        let dock = request.dock.take();
        let gesture = request.gesture.map(|(_, stage)| stage.settled(id));
        let outcome = gesture.map_or(outcome, gesture::GestureStage::outcome);
        self.revise().finish(id, outcome);
        let revision = self.view.snapshot.revision;
        self.view.completed_revision = revision;
        if outcome.needs_reload() {
            self.view.reload_revision = revision;
        }
        if let Some(field) = id.0.retry_field {
            let retry = self.retry_state(field);
            retry.pending -= 1;
            if outcome.needs_reload() {
                retry.reload_revision = revision;
            }
        }
        if turn.is_none() && dock.is_none() && gesture.is_none() {
            self.view.other_completed = revision;
            if outcome.needs_reload() {
                self.view.other_reload = revision;
            }
        }
        let _ = id.0.completion.set(Completion { revision, outcome, notice, plugin, turn, dock, gesture });
    }
}

struct Shared {
    state: Mutex<State>,
    changes: watch::Sender<()>,
}

impl Shared {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn lock_shown(&self, shown: &Arc<SaveSnapshot>) -> Option<MutexGuard<'_, State>> {
        let state = self.lock();
        Arc::ptr_eq(shown, &state.view.snapshot).then_some(state)
    }

    fn publish(&self, state: MutexGuard<'_, State>) {
        drop(state);
        self.notify();
    }

    fn notify(&self) {
        self.changes.send_replace(());
    }
}

#[derive(Clone)]
pub struct SaveIssues(Arc<Shared>);

impl Default for SaveIssues {
    fn default() -> Self {
        Self(Arc::new(Shared {
            state: Mutex::default(),
            changes: watch::channel(()).0,
        }))
    }
}

impl SaveIssues {
    pub const LIMIT: usize = 64;

    pub fn window(&self) -> SaveWindow {
        let mut state = self.0.lock();
        state.window += 1;
        SaveWindow { issues: self.clone(), generation: state.window }
    }

    pub fn snapshot(&self) -> SaveSnapshot {
        self.view().as_ref().clone()
    }

    pub fn view(&self) -> Arc<SaveSnapshot> {
        self.0.lock().view.snapshot.clone()
    }

    pub fn subscribe(&self) -> (SaveSnapshot, SaveChanges) {
        let changes = self.0.changes.subscribe();
        let subscription = SaveChanges {
            shared: Arc::downgrade(&self.0),
            seen: self.0.lock().view.clone(),
            changes,
        };
        (subscription.seen.snapshot.as_ref().clone(), subscription)
    }

    pub fn retry_target(&self, id: &SaveId) -> Option<SaveTarget> {
        self.0.lock().retry_target(id)
    }

    pub fn acknowledge(&self, id: &SaveId) -> bool {
        id.0.plugin.is_none() && id.0.completion.get().is_some_and(|done| {
            done.turn.is_none() && done.dock.is_none() && done.gesture.is_none()
        })
            && self.acknowledge_locked(self.0.lock(), id)
    }

    pub fn acknowledge_shown(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> bool {
        if id.gesture_stage().is_some() {
            return false;
        }
        if id.0.completion.get().is_some_and(|done| done.dock.is_some()) {
            return self.acknowledge_dock(shown, id);
        }
        if id.turn_receipt().is_some() {
            return self.acknowledge_turn(shown, id);
        }
        self.0.lock_shown(shown).is_some_and(|state| self.acknowledge_locked(state, id))
    }

    fn acknowledge_locked(&self, mut state: MutexGuard<'_, State>, id: &SaveId) -> bool {
        if !state.acknowledge(id) {
            return false;
        }
        self.0.publish(state);
        true
    }

    pub fn acknowledge_omitted(&self, shown: &Arc<SaveSnapshot>) -> bool {
        let Some(mut state) = self.0.lock_shown(shown) else { return false };
        if shown.omitted == 0 {
            return false;
        }
        state.revise().omitted = 0;
        self.0.publish(state);
        true
    }

    #[cfg(test)]
    pub(crate) fn hold_lock_for_test(&self) -> LockHold<'_> {
        LockHold { shared: &self.0, state: Some(self.0.lock()), notify: false }
    }
}

#[cfg(test)]
pub(crate) struct LockHold<'a> {
    shared: &'a Shared,
    state: Option<MutexGuard<'a, State>>,
    notify: bool,
}

#[cfg(test)]
impl LockHold<'_> {
    pub(crate) fn revise_for_test(&mut self) {
        if let Some(state) = &mut self.state {
            state.revise();
            self.notify = true;
        }
    }
}

#[cfg(test)]
impl Drop for LockHold<'_> {
    fn drop(&mut self) {
        self.state.take();
        if self.notify {
            self.shared.notify();
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Preference {
    Language(Language),
    IslandShown(bool),
}

pub(crate) enum KeepResult {
    Confirmed,
    Changed(Preference),
    Unread,
    Stale,
}

impl Desk {
    pub(crate) fn keep_shown(
        &self,
        shown: &Arc<SaveSnapshot>,
        id: &SaveId,
        expected: Preference,
        active: &AtomicBool,
    ) -> KeepResult {
        let Some(entry) = shown.entries.iter().find(|entry| &entry.id == id) else {
            return KeepResult::Stale;
        };
        if !active.load(Ordering::Acquire) || !entry.outcome.is_some_and(SaveOutcome::needs_attention)
            || shown.omitted_pending > 0
            || shown.entries.iter().any(|other| other.outcome.is_none() && entry.target.same_field(&other.target))
        {
            return KeepResult::Stale;
        }
        let log = &self.save_issues.0;
        let result = self.kept.edit(|parts| {
            let current = match (expected, &entry.target) {
                (Preference::Language(_), SaveTarget::Language { .. }) => {
                    general_edit::read_language(parts.get(LANGUAGE)).map(Preference::Language)
                }
                (Preference::IslandShown(_), SaveTarget::IslandShown { .. }) => {
                    general_edit::read_visibility(parts.get("island_off")).map(Preference::IslandShown)
                }
                _ => return Ok(KeepResult::Stale),
            };
            let Some(mut state) = log.lock_shown(shown) else { return Ok(KeepResult::Stale) };
            let Some(current) = current else { return Ok(KeepResult::Unread) };
            if current != expected {
                return Ok(KeepResult::Changed(current));
            }
            if !active.swap(false, Ordering::AcqRel) || !state.acknowledge(id) {
                return Ok(KeepResult::Stale);
            }
            Ok(KeepResult::Confirmed)
        }).unwrap_or(KeepResult::Unread);
        if matches!(result, KeepResult::Confirmed) {
            log.notify();
        }
        result
    }
}

#[must_use]
pub struct SaveChanges {
    shared: Weak<Shared>,
    seen: View,
    changes: watch::Receiver<()>,
}

impl SaveChanges {
    pub fn view(&self) -> Arc<SaveSnapshot> {
        self.seen.snapshot.clone()
    }

    pub fn completed_revision(&self) -> u64 {
        self.seen.completed_revision
    }

    pub fn reload_revision(&self) -> u64 {
        self.seen.reload_revision
    }

    pub async fn changed(&mut self) -> Option<SaveSnapshot> {
        loop {
            self.changes.changed().await.ok()?;
            let shared = self.shared.upgrade()?;
            let latest = shared.lock().view.clone();
            if latest.snapshot.revision != self.seen.snapshot.revision {
                self.seen = latest;
                return Some(self.seen.snapshot.as_ref().clone());
            }
        }
    }
}

#[derive(Clone)]
pub struct SaveWindow {
    issues: SaveIssues,
    generation: u64,
}

impl SaveWindow {
    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn begin(&self, target: SaveTarget) -> SaveRequest {
        self.begin_locked(self.issues.0.lock(), target, None)
    }

    pub(crate) fn begin_login(&self, on: bool) -> SaveRequest {
        self.register(self.issues.0.lock(), SaveTarget::AtLogin, None, None, Some(on))
    }

    pub fn claim_retry(&self, shown: &Arc<SaveSnapshot>, id: &SaveId) -> Option<(SaveTarget, SaveRequest)> {
        let mut state = self.issues.0.lock_shown(shown)?;
        let target = state.retry_target(id)?;
        let request = self.begin_locked(state, target.clone(), None);
        Some((target, request))
    }

    fn begin_locked(
        &self,
        state: MutexGuard<'_, State>,
        target: SaveTarget,
        notice: Option<(NoticeAction, NoticeChange)>,
    ) -> SaveRequest {
        self.register(state, target, notice, None, None)
    }

    fn register(
        &self,
        mut state: MutexGuard<'_, State>,
        target: SaveTarget,
        notice: Option<(NoticeAction, NoticeChange)>,
        plugin: Option<plugin::Installation>,
        login_choice: Option<bool>,
    ) -> SaveRequest {
        state.number += 1;
        let retry_field = match &target {
            SaveTarget::Language { .. } => Some(RetryField::Language),
            SaveTarget::IslandShown { .. } => Some(RetryField::IslandShown),
            _ => None,
        };
        if let Some(field) = retry_field {
            state.retry_state(field).pending += 1;
        }
        let id = SaveId(Arc::new(Order {
            window: self.generation,
            number: state.number,
            retry_field,
            login_choice,
            notice,
            plugin,
            superseded: AtomicBool::new(false),
            completion: OnceLock::new(),
        }));
        let turn = matches!(target, SaveTarget::Turn(_)).then_some(TurnReceipt::Unknown);
        let gesture = match &target {
            SaveTarget::Gesture(change) => Some((*change, gesture::GestureStage::Unknown)),
            _ => None,
        };
        let dock = matches!(target, SaveTarget::Dock(_)).then_some(dock::DockRecord {
            receipt: dock::DockReceipt::Unknown, owner: None,
        });
        state.revise().begin(id.clone(), target);
        let request = SaveRequest { issues: Some(self.issues.clone()), id, turn, dock, gesture };
        self.issues.0.publish(state);
        request
    }
}

#[must_use]
pub struct SaveRequest {
    issues: Option<SaveIssues>,
    dock: Option<dock::DockRecord>,
    gesture: Option<(gesture::GestureChange, gesture::GestureStage)>,
    id: SaveId,
    turn: Option<TurnReceipt>,
}

impl SaveRequest {
    pub fn id(&self) -> SaveId {
        self.id.clone()
    }

    pub fn finish(mut self, outcome: SaveOutcome) {
        if self.turn.is_some() && outcome == SaveOutcome::Cancelled {
            self.turn = Some(TurnReceipt::Cancelled);
        }
        let outcome = self.dock.as_ref().map_or(outcome, |record| record.receipt.outcome());
        self.complete(self.turn.map_or(outcome, TurnReceipt::outcome), None);
    }

    fn complete(&mut self, outcome: SaveOutcome, notice: Option<NoticeCompletion>) {
        self.settle(outcome, notice, None);
    }

    fn settle(&mut self, outcome: SaveOutcome, notice: Option<NoticeCompletion>, plugin: Option<PluginCompletion>) {
        if let Some(issues) = self.issues.take() {
            let mut state = issues.0.lock();
            state.finish(self, outcome, notice, plugin);
            issues.0.publish(state);
        }
    }
}

impl Drop for SaveRequest {
    fn drop(&mut self) {
        let notice = self.id.0.notice.map(|_| NoticeCompletion::Abandoned);
        let plugin = self.id.0.plugin.as_ref().map(|_| PluginCompletion::Unknown);
        self.settle(SaveOutcome::Unknown, notice, plugin);
    }
}
