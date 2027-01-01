pub(super) mod confirm;
pub(super) mod docks;
pub(super) mod gestures;
pub(super) mod order;
pub(super) mod turn;
pub(super) mod wheel;
mod batch;
mod change;
mod sections;
#[path = "open_apps/undo.rs"]
mod app_undo;

use std::{path::PathBuf, sync::Arc};
use std::{collections::HashMap, time::Duration};

use app_kit::{Lang, Theme, button::Button, empty::{Empty, EmptyKind}, form::{FormEvent, FormTyped, Value}, unit};
use futures::{StreamExt, channel::mpsc::unbounded};
use gpui::{AnyElement, Context, IntoElement, ParentElement, SharedString, Styled, Task, Window, div};

use super::{FreshSettings, before::Before, body::said, motion, pages, plugin_edit::table_undo::TableUndo, try_update::TryUpdate, undo::{MOST, UndoOf}, ways};
use crate::{
    Source, Watching, Word, deputy, desktop, pages::{self as old, NETWORK, PERMISSIONS, PROVIDERS}, permissions,
    proxy, spec, updates,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stage {
    Saved,
    Saving(u64),
    Writing(u64),
    Waiting,
    TableBlocked(Word),
    Cleared,
    Missed,
}

impl Stage {
    fn word(self) -> Word {
        match self {
            Self::Saved => Word::SavedSetting,
            Self::Saving(_) | Self::Writing(_) => Word::SavingSetting,
            Self::Waiting => Word::TableWaits,
            Self::TableBlocked(why) => why,
            Self::Cleared => Word::SecretCleared,
            Self::Missed => Word::UndoFailed,
        }
    }
}

struct Done {
    stamp: u64,
    page: SharedString,
    key: SharedString,
    title: SharedString,
    from: Option<Before>,
    gesture: Option<gestures::Saved>,
    wheel: Option<Value>,
    dock: Option<docks::Saved>,
    undone: bool,
    stage: Stage,
    batch: u64,
}

impl Done {
    fn command(&self) -> Option<&super::plugin_beside::CommandStep> {
        let Before::Beside(step) = self.from.as_ref()? else { return None };
        let order::BesideStep::Command(command) = step.as_ref() else { return None };
        Some(command)
    }

    fn is_of(&self, plugin: &str) -> bool {
        spec::parts(&self.key).is_some_and(|(owner, _)| owner == plugin)
    }
}

const HOME_PAGE: &str = "fuyu#home";

#[derive(Default)]
pub(super) struct Topics {
    pub(super) seats: super::places::seat::Seats,
    pub(super) visibility: super::places::bar::State,
    docks: docks::State,
    gestures: gestures::State,
    turn: turn::State,
    batch: u64,
    batches: u64,
    wheel: wheel::State,
    pub(in crate::fresh) confirm: Option<confirm::ConfirmAction>,
    done: Option<Done>,
    older: Vec<Done>,
    typed: HashMap<SharedString, Value>,
    replay: Option<Task<()>>,
    watching: Option<(Watching, Task<()>)>,
}

impl FreshSettings {
    pub(super) fn leave_topic(&mut self, stays: bool) {
        self.topics.seats.leave();
        self.topics.visibility.leave();
        if !stays {
            self.forget_topic();
        }
        self.topics.gestures.leave();
        self.topics.turn.leave();
        self.topics.wheel.leave();
        self.topics.docks.leave();
        self.topics.watching = None;
        self.topics.replay = None;
        if self.at == super::backup::PAGE {
            self.leave_backups();
        }
    }

    pub(super) fn watch_topic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.turn_stage(window, cx);
        if self.at == pages::GESTURES {
            self.watch_wheel(window, cx);
            self.watch_turns(window, cx);
        }
        if self.at == old::TROUBLE {
            self.read_report(window, cx);
        }
        if self.at == super::backup::PAGE {
            self.read_backups(cx);
        }
        if self.at != PERMISSIONS || self.topics.watching.is_some() {
            return;
        }
        let (tell, mut told) = unbounded();
        let Some(watching) = self.source.watch_permissions(Box::new(move || drop(tell.unbounded_send(())))) else { return };
        let follow = cx.spawn_in(window, async move |this, cx| {
            while told.next().await.is_some() {
                if this.update(cx, |this, cx| this.reload(cx)).is_err() {
                    return;
                }
            }
        });
        self.topics.watching = Some((watching, follow));
    }

    pub(super) fn tell(&mut self, write: impl FnOnce(&dyn Source) -> Result<Option<PathBuf>, String> + Send + 'static, window: &mut Window, cx: &mut Context<Self>) {
        self.changes += 1;
        self.problem = None;
        if pages::is_tab(&self.at) {
            let serial = self.changes;
            self.save(write, move |this, result, _, cx| {
                this.finish_write(serial, result.is_ok(), cx);
                match result {
                    Ok(None) => {}
                    Ok(Some(path)) => this.say_problem(Word::SetAside, &path.display().to_string(), cx),
                    Err(why) => {
                        this.say_problem(Word::NotSaved, &why, cx);
                        this.reload(cx);
                    }
                }
            }, window, cx);
        } else {
            self.send(Box::new(write), cx);
        }
        self.fill(window, cx);
        self.panels.look_again(cx);
    }

    fn finish_write(&mut self, serial: u64, saved: bool, cx: &mut Context<Self>) {
        if saved { self.refresh_app_lists(cx); }
        let stage = Stage::Writing(serial);
        let topics = &mut self.topics;
        if saved {
            for done in topics.older.iter_mut().chain(&mut topics.done).filter(|done| done.stage == stage) {
                done.stage = Stage::Saved;
            }
        } else {
            topics.older.retain(|done| done.stage != stage);
            if topics.done.as_ref().is_some_and(|done| done.stage == stage) {
                topics.done = topics.older.pop();
                self.undid(UndoOf::Topic);
            }
        }
        cx.notify();
    }

    pub(super) fn tab_writing(&self) -> bool {
        self.apps_busy() || self.topics.wheel.busy() || self.at == pages::GESTURES && self.topics.turn.busy()
            || self.topics.done.as_ref().is_some_and(|done| matches!(done.stage, Stage::Writing(_)))
    }

    pub(super) fn topic_event(&mut self, event: &FormEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let FormEvent::Change { key, value } = event && let Some(list) = super::open_apps::List::from_key(key) {
            return self.edit_apps(list, |snapshot, key| crate::AppListEdit::change(snapshot, key, value), window, cx);
        }
        if let FormEvent::Change { key, value } = event && key.as_ref() == ways::ADD_PAGE {
            if let Some((key, value)) = ways::added(value, self.known.island.collapse) {
                self.topic_event(&FormEvent::Change { key, value }, window, cx);
            }
            return;
        }
        match event {
            FormEvent::Press(key) if key.as_ref() == deputy::OFF => self.choose_deputy(None, window, cx),
            FormEvent::Press(key) if desktop::is_remove(key) => {
                if let Some(id) = desktop::remove_id(key)
                    && let Some(write) = self.known.remove_desktop_card(id)
                {
                    self.tell(write, window, cx);
                    self.reload(cx);
                }
            }
            FormEvent::Press(key) if key.as_ref() == proxy::SAVE => {
                self.take_topic_typed();
                let lang = Theme::of(cx).lang;
                let pending_password = self.form.read(cx).secret_typed(proxy::PASSWORD, cx).map(|text| text.to_string());
                let has_pending_password = pending_password.is_some();
                let pasted_auth = self.known.draft.drops_credentials();
                let prev_proxy = self.known.proxy.clone();
                match self.known.save_proxy(pending_password) {
                    Ok((next, write)) => {
                        let title = if has_pending_password {
                            crate::row::say(("网络与密码", "Network and password"), lang)
                        } else {
                            Word::TabNetwork.shared(lang)
                        };
                        self.changes += 1;
                        self.problem = None;
                        self.save(
                            write,
                            move |this, result, window, cx| {
                                match result {
                                    Ok(aside) => {
                                        this.known.proxy = next.clone();
                                        this.known.draft = proxy::Draft::of(&next);
                                        if has_pending_password {
                                            Arc::make_mut(&mut this.known.facts).proxy_password = Some(true);
                                            this.form.update(cx, |form, cx| {
                                                form.clear_secret(proxy::PASSWORD, window, cx);
                                            });
                                        }
                                        this.remember(proxy::SAVE.into(), title, Some(Before::Proxy(Box::new(prev_proxy))), cx);
                                        if let Some(path) = aside {
                                            this.say_problem(Word::SetAside, &path.display().to_string(), cx);
                                        } else if pasted_auth {
                                            this.problem = Some(super::changes::Problem {
                                                what: crate::row::say(("链接里的账号和密码未自动保存", "Credentials in the link were not saved"), lang),
                                                why: crate::row::say(("请在「用户名」和「密码」栏重新填写并确认", "Re-enter and confirm them in User name and Password"), lang),
                                                is_note: true,
                                            });
                                        }
                                    }
                                    Err(why) => this.say_problem(Word::NotSaved, &why, cx),
                                }
                                this.fill(window, cx);
                                this.panels.look_again(cx);
                                cx.notify();
                            },
                            window,
                            cx,
                        );
                    }
                    Err(why) => self.say_problem(Word::NotSaved, why.text(lang), cx),
                }
            }
            FormEvent::Press(key) if key.as_ref() == crate::island::ARRANGE_GLANCE => {
                if !self.source.arrange_glance() {
                    self.say_problem(Word::NotDone, Word::ArrangeUnavailable.text(Theme::of(cx).lang), cx);
                }
            }
            FormEvent::Press(key) => {
                if key.as_ref() == updates::CHECK {
                    self.pick_update(window, cx);
                }
                if key.as_ref() == permissions::CHECK {
                    self.check_permissions(window, cx);
                }
                if let Some(name) = key.strip_prefix(permissions::PREFIX) {
                    self.open_permission(name.to_owned(), cx);
                }
            }
            FormEvent::Change { key, value } if docks::handles(key) => self.choose_dock(key, value, window, cx),
            FormEvent::Change { key, value } if wheel::handles(key) => self.choose_wheel(key, value, window, cx),
            FormEvent::Change { key, value } if crate::TurnField::from_key(key).is_some() => {
                self.choose_turn(key, value, window, cx);
            }
            FormEvent::Change { key, value } => {
                let lang = Theme::of(cx).lang;
                if self.intercept_confirm(key, value, window, cx) {
                    return;
                }
                if self.at == pages::MOTION {
                    self.stop_sample(window, cx);
                    if !motion::valid_points(key, value) {
                        let why = crate::row::say(("请填写四个坐标，x 在 0 到 1 之间，y 在 -0.3 到 1.3 之间", "Enter four coordinates with X from 0 to 1 and Y from -0.3 to 1.3."), lang);
                        self.say_problem(Word::NotSaved, &why, cx);
                        return;
                    }
                }
                let sections = self.topic_sections(lang);
                let field = sections.iter().flat_map(|section| &section.fields).find(|field| field.key == *key);
                let before = field.map(|field| (field.title.clone(), field.control.value()));
                let whole = self.before(key, before.as_ref().and_then(|(_, from)| from.clone()));
                let serial = self.changes;
                let is_kept = self.topic_change(key, value, window, cx);
                self.replay(window, cx);
                if is_kept && let Some((title, from)) = before
                    && from.as_ref() != Some(value)
                    && key.as_ref() != proxy::PASSWORD
                    && (!key.starts_with(proxy::PREFIX) || self.known.is_proxy_saved())
                {
                    let stage = if pages::is_tab(&self.at) && serial != self.changes { Stage::Writing(self.changes) } else { Stage::Saved };
                    self.remember_as(key.clone(), title, whole, stage, cx);
                }
            }
        }
    }

    pub(super) fn stop_replay(&mut self) {
        self.topics.replay = None;
    }

    fn replay(&mut self, window: &Window, cx: &mut Context<Self>) {
        self.stop_replay();
        if self.at != pages::MOTION || self.stage.is_acting() || self.quiet_preview(cx) {
            return;
        }
        let open = self.side_shown() != app_shell_core::settings::Side::Open;
        let motion = Theme::of(cx).motion;
        let (_, shut, opened) = motion::timetable(self.known.island.motion, motion);
        self.topics.replay = Some(cx.spawn_in(window, async move |this, cx| {
            cx.background_executor().timer(motion.travel).await;
            this.try_update_in(cx, |this, window, cx| {
                if !this.quiet_preview(cx) {
                    this.stage_to(open, window, cx);
                }
            });
            cx.background_executor().timer(Duration::from_millis(if open { opened } else { shut }) + motion.slow).await;
            this.try_update_in(cx, |this, window, cx| this.turn_stage(window, cx));
        }));
    }

    pub(super) fn forget_topic(&mut self) {
        self.topics.done = None;
        self.topics.older.clear();
    }

    pub(super) fn forget_change(&mut self, key: &str) {
        if self.field_note(key) { return; }
        let topics = &mut self.topics;
        if topics.done.as_ref().is_some_and(|done| done.key == key) {
            topics.done = topics.older.pop();
        } else if let Some(at) = topics.older.iter().rposition(|done| done.key == key) {
            topics.older.remove(at);
        } else {
            return;
        }
        self.undid(UndoOf::Topic);
    }

    pub(super) fn note_topic_typed(&mut self, event: &FormTyped) {
        let typed = &mut self.topics.typed;
        match &event.value {
            Some(value) => drop(typed.insert(event.key.clone(), value.clone())),
            None => drop(typed.remove(&event.key)),
        }
    }

    pub(super) fn take_topic_typed(&mut self) {
        for (key, value) in std::mem::take(&mut self.topics.typed) {
            self.known.draft.take(&key, &value);
        }
    }

    pub(super) fn forget_bar_topics(&mut self) {
        self.topics.older.retain(|done| !pages::is_on_bar(&done.key));
        self.topics.done.take_if(|done| pages::is_on_bar(&done.key));
    }

    pub(super) fn expire_table_notes(&mut self, read: u64) {
        let expired = |done: &Done| matches!(&done.from, Some(Before::Table(step)) if step.read != read);
        self.topics.older.retain(|done| !expired(done));
        if self.topics.done.as_ref().is_some_and(expired) {
            self.topics.done = self.topics.older.pop();
            self.undid(UndoOf::Topic);
        }
    }

    pub(super) fn take_table_draft(&mut self, key: &SharedString) -> Option<Arc<TableUndo>> {
        let draft = |done: &Done| done.page == self.at && done.key == *key && done.stage == Stage::Waiting
            && matches!(&done.from, Some(Before::Table(_)));
        let topics = &mut self.topics;
        let index = topics.older.iter().rposition(draft);
        let done = if let Some(at) = index {
            &mut topics.older[at]
        } else {
            topics.done.as_mut().filter(|d| draft(d))?
        };
        let Some(Before::Table(step)) = &mut done.from else { return None };
        let prior = step.clone();
        if step.local_only() {
            if let Some(at) = index {
                topics.older.remove(at);
            } else {
                topics.done = topics.older.pop();
                self.undid(UndoOf::Topic);
            }
        } else {
            Arc::make_mut(step).clear_drafts();
            done.stage = Stage::Saved;
        }
        Some(prior)
    }

    fn next_table(&self) -> Option<(&SharedString, &Arc<TableUndo>, Stage)> {
        let done = self.topics.done.as_ref()?;
        let next = if done.undone || done.status_only() { self.topics.older.last()? } else { done };
        if next.page != self.at { return None; }
        let Before::Table(step) = next.from.as_ref()? else { return None };
        Some((&next.key, step, next.stage))
    }

    fn table_button(&self) -> Option<(u64, u64, u64)> {
        let (_, step, _) = self.next_table()?;
        Some((step.serial, self.undo_stamp, self.changes))
    }

    pub(super) fn update_table_note(
        &mut self, key: &SharedString, serial: u64, reverting: bool,
        update: impl FnOnce(&mut Arc<TableUndo>) -> Stage,
    ) {
        let matches = |done: &Done| done.page == self.at && done.key == *key && done.stage == Stage::Saving(serial);
        let topics = &mut self.topics;
        let index = topics.older.iter().position(matches);
        let done = if let Some(at) = index {
            &mut topics.older[at]
        } else if let Some(done) = topics.done.as_mut().filter(|d| matches(d)) {
            done
        } else {
            return;
        };
        let Some(Before::Table(step)) = &mut done.from else {
            done.stage = Stage::Saved;
            return;
        };
        done.stage = update(step);
        if done.stage == Stage::Saved && reverting {
            done.undone = true;
            done.from = None;
        } else if matches!(done.stage, Stage::TableBlocked(_)) {
            done.from = None;
        }
        if done.from.is_none() {
            if let Some(at) = index {
                topics.older.remove(at);
            } else {
                self.undid(UndoOf::Topic);
            }
        }
    }

    pub(super) fn forget_unsaved(&mut self, plugin: &str) {
        let is_lost = |done: &mut Done| done.is_of(plugin) && !matches!(done.from, Some(Before::Field(_)))
            && matches!(done.stage, Stage::Saving(_) | Stage::Waiting);
        self.topics.older.extract_if(.., is_lost).for_each(drop);
        if self.topics.done.take_if(is_lost).is_some() {
            self.topics.done = self.topics.older.pop();
        }
    }

    pub(super) fn latest_command(&self, serial: u64) -> bool {
        self.topics.done.as_ref().is_some_and(|done| done.page == self.at && done.stage == Stage::Saving(serial)
            && done.command().is_some())
    }

    pub(super) fn command_receipt(&mut self, serial: u64, saved: app_kernel::KeySnapshot, reverting: bool) {
        let topics = &mut self.topics;
        let mut actions = topics.done.iter_mut().chain(topics.older.iter_mut().rev());
        let Some(done) = actions.find(|done| done.page == self.at && done.stage == Stage::Saving(serial)) else { return };
        let Some(step) = done.command() else { return };
        let target = if reverting {
            let Some(prior) = actions.find(|prior| prior.page == done.page && prior.key == done.key) else { return };
            if !prior.command().is_some_and(|previous| previous.leads_to(step)) { return; }
            prior
        } else {
            done
        };
        if let Some(step) = target.command() {
            let command = order::BesideStep::Command(step.with_receipt(saved));
            target.from = Some(Before::Beside(std::rc::Rc::new(command)));
        }
    }

    pub(super) fn forget_stale_commands(&mut self) {
        if !self.plugin_edit.has_read(self.reading.get()) { return; }
        loop {
            let Some(top) = self.topics.done.as_ref() else { return };
            let previous = top.undone || top.status_only();
            let Some(done) = (if previous { self.topics.older.last() } else { Some(top) }) else { return };
            if done.page != self.at || !matches!(done.stage, Stage::Saved | Stage::Missed)
                || !done.command().is_some_and(|step| step.stale(&self.known.keys))
            {
                return;
            }
            let older = self.topics.older.pop();
            if !previous {
                self.topics.done = older;
            }
            self.undid(UndoOf::Topic);
        }
    }

    pub(super) fn has_topic_note(&self) -> bool {
        self.topics.done.as_ref().is_some_and(|done| done.page == self.at)
    }

    pub(super) fn remember(&mut self, key: SharedString, title: SharedString, from: Option<Before>, cx: &mut Context<Self>) {
        self.remember_as(key, title, from, Stage::Saved, cx);
    }

    pub(super) fn remember_as(&mut self, key: SharedString, title: SharedString, from: Option<Before>, stage: Stage, cx: &mut Context<Self>) {
        if from.is_none() && self.field_notice(&key, &title, stage) {
            return;
        }
        if pages::is_on_bar(&key) {
            self.forget_bar_undo();
        }
        let done = Done { stamp: 0, page: self.at.clone(), key, title, from, gesture: None, wheel: None, dock: None, undone: false, stage, batch: self.topics.batch };
        self.topics.visibility.show_previous = false;
        if self.topics.visibility.busy() {
            self.topics.visibility.newer += 1;
        } else if matches!(&done.from, Some(Before::Visibility(_))) && self.topics.visibility.newer > 0 && self.topics.done.is_some() {
            let older = &mut self.topics.older;
            let at = (older.len() + 1).saturating_sub(self.topics.visibility.newer);
            older.insert(at, done);
            if older.len() > MOST {
                older.remove(0);
            }
            self.can_undo(UndoOf::Topic);
            cx.notify();
            return;
        }
        if let Some(prior) = self.topics.done.take().filter(|done| pages::is_same_place(&done.page, &self.at) && !done.undone && !done.status_only() && done.has_before()) {
            if self.topics.older.len() >= MOST {
                self.topics.older.remove(0);
            }
            self.topics.older.push(prior);
        }
        self.topics.done = Some(done);
        if self.next_table().is_some() || self.detail_note() || self.has_topic_undo() || self.tab_writing() {
            self.can_undo(UndoOf::Topic);
            if let Some(done) = &mut self.topics.done {
                done.stamp = self.undo_stamp;
            }
        }
        cx.notify();
    }

    pub(super) fn visibility_undone(&mut self, saved: &Arc<super::places::bar::Saved>) {
        let same = |done: &Done| matches!(&done.from, Some(Before::Visibility(entry)) if Arc::ptr_eq(entry, saved));
        let done = if self.topics.done.as_ref().is_some_and(same) {
            self.topics.done.take()
        } else {
            self.topics.older.iter().position(same).map(|index| self.topics.older.remove(index))
        };
        let Some(done) = done else { return };
        self.undid(UndoOf::Topic);
        if self.topics.done.as_ref().is_none_or(|latest| latest.undone) {
            self.topics.done = Some(Done { undone: true, from: None, ..done });
        }
    }

    pub(super) fn seat_waiting(&self) -> bool {
        self.topics.done.iter().chain(&self.topics.older).any(|done| {
            matches!(done.from, Some(Before::Seat(_))) && matches!(done.stage, Stage::Saving(_))
        })
    }

    pub(super) fn mark_seat_undo(&mut self, serial: u64) {
        if self.topics.done.as_ref().is_some_and(|done| done.undone || done.status_only()) {
            self.topics.done = self.topics.older.pop();
        }
        if let Some(done) = &mut self.topics.done {
            done.stage = Stage::Saving(serial);
        }
        self.next_undo_stamp();
    }

    pub(super) fn seat_answer(
        &mut self, serial: u64, undo: bool, saved: Option<Arc<super::places::seat::Change>>, unconfirmed: bool,
    ) -> bool {
        let topics = &mut self.topics;
        let matches = |done: &Done| done.page == self.at && done.stage == Stage::Saving(serial)
            && matches!(done.from, Some(Before::Seat(_)));
        let top = topics.done.as_ref().is_some_and(matches);
        let Some(done) = topics.done.iter_mut().chain(&mut topics.older).find(|done| matches(done)) else { return false };
        match (saved, undo) {
            (Some(change), false) => {
                done.from = Some(Before::Seat(Some(change)));
                done.stage = Stage::Saved;
                self.can_undo(UndoOf::Topic);
            }
            (Some(_), true) if top => {
                done.from = None;
                done.undone = true;
                done.stage = Stage::Saved;
                self.undid(UndoOf::Topic);
            }
            (None, true) if !unconfirmed => done.stage = Stage::Missed,
            _ if top => {
                topics.done = topics.older.pop();
                if undo { self.undid(UndoOf::Topic); } else { self.next_undo_stamp(); }
            }
            _ => {
                topics.older.retain(|done| !matches(done));
                self.next_undo_stamp();
            }
        }
        top
    }

    pub(super) fn undo_topic(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.topics.visibility.busy() || !self.has_topic_undo() {
            return;
        }
        if self.at == old::LAYOUT && self.detail_blocked(window, cx) { return; }
        if pages::plugin_of(&self.at).is_some() && (self.detail_blocked(window, cx) || self.undo_detail(window, cx)) {
            return;
        }
        if let Some((key, step, stage)) = self.next_table() {
            let (key, step) = (key.clone(), step.clone());
            if let Some((next, stage)) = self.undo_table(&key, step, stage, window, cx) {
                let latest = self.topics.done.take().filter(|done| !done.undone && !done.status_only());
                let Some(mut done) = latest.or_else(|| self.topics.older.pop()) else { return };
                done.undone = next.is_none();
                done.from = next.map(Before::Table);
                done.stage = stage;
                if done.undone {
                    self.undid(UndoOf::Topic);
                } else {
                    self.next_undo_stamp();
                }
                self.topics.done = Some(done);
                self.fill(window, cx);
                cx.notify();
            }
            return;
        }
        let next = self.topics.done.as_ref().filter(|done| !done.undone && !done.status_only()).or_else(|| self.topics.older.last());
        if let Some(done) = next && let Some(Before::Seat(Some(saved))) = &done.from {
            return self.undo_seat(saved.clone(), done.title.clone(), window, cx);
        }
        if let Some(Before::Visibility(saved)) = next.and_then(|done| done.from.as_ref()) {
            return self.undo_visibility(Arc::clone(saved), window, cx);
        }
        if self.undo_app_list(window, cx) || self.undo_turn(window, cx) || self.undo_batch(window, cx) {
            return;
        }
        if self.undo_dock(window, cx) || self.undo_gesture(window, cx) || self.undo_wheel(window, cx) {
            return;
        }
        let latest = self.topics.done.take().filter(|done| !done.undone && !done.status_only());
        let Some(mut done) = latest.or_else(|| self.topics.older.pop()) else { return };
        let Some(from) = done.from.take() else { return };
        self.undid(UndoOf::Topic);
        let serial = self.changes;
        let undone = self.return_to(&done.key, from, window, cx);
        if undone {
            if pages::is_tab(&self.at) && serial != self.changes {
                done.stage = Stage::Writing(self.changes);
            } else if pages::plugin_of(&self.at).is_some() {
                if let Some(current) = &self.topics.done
                    && current.key == done.key
                    && matches!(current.stage, Stage::Saving(_) | Stage::Waiting)
                {
                    done.stage = current.stage;
                } else if self.plugin_edit.has_table_draft(&done.key) {
                    done.stage = Stage::Waiting;
                } else if serial != self.changes {
                    done.stage = Stage::Saving(self.changes);
                }
            }
            self.topics.done = Some(Done { undone: true, ..done });
        } else {
            self.topics.done = None;
            if self.problem.is_none() {
                self.say_problem(Word::UndoFailed, "", cx);
            }
        }
        cx.notify();
    }

    pub(super) fn has_topic_undo(&self) -> bool {
        if self.apps_block_undo() || self.seat_waiting() || self.turn_blocks_undo() { return false; }
        let next = self.topics.done.as_ref().filter(|done| !done.undone && !done.status_only()).or_else(|| self.topics.older.last());
        if let Some(Before::Seat(Some(_))) = next.and_then(|done| done.from.as_ref())
            && !self.plugin_edit.has_read(self.reading.get())
        {
            return false;
        }
        if pages::plugin_of(&self.at).is_some() && let Some(ready) = self.detail_ready() {
            return ready;
        }
        if self.tab_writing() {
            return false;
        }
        if self.topics.done.as_ref().is_some_and(|done| matches!(done.stage, Stage::Saving(_))) {
            return false;
        }
        if let Some((key, step, stage)) = self.next_table() {
            return self.table_ready(key, step, stage);
        }
        if self.at == old::WINGS && self.topics.docks.waiting() {
            return false;
        }
        if pages::is_tab(&self.at) && (self.gesture_blocks_undo() || self.wheel_blocks_undo()) {
            return false;
        }
        self.topics.done.as_ref().is_some_and(|done| pages::is_same_place(&done.page, &self.at) && if done.undone { !self.topics.older.is_empty() } else { done.has_before() })
    }

    pub(super) fn topic_failed(&self) -> bool {
        self.topics.done.as_ref().is_some_and(|done| done.stage == Stage::Missed && pages::is_same_place(&done.page, &self.at))
    }

    pub(super) fn topic_said(&self, lang: Lang) -> Option<SharedString> {
        let done = self.topics.done.as_ref().filter(|done| pages::is_same_place(&done.page, &self.at) && (self.problem.is_none() || done.stage == Stage::Missed))?;
        let word = if done.undone && !self.tab_writing() && !matches!(done.stage, Stage::Saving(_) | Stage::Waiting) { Word::UndoneSetting } else { done.stage.word() };
        Some(format!("{} · {}", done.title, word.text(lang)).into())
    }

    pub(super) fn topic_feedback(&self, theme: &Theme, cx: &Context<Self>) -> Option<AnyElement> {
        if self.topics.visibility.busy() {
            return Some(said("visibility-saving", Word::BarSaving.shared(theme.lang), None, theme));
        }
        if self.at == old::WINGS && let Some(feedback) = self.dock_feedback(theme) {
            return Some(feedback);
        }
        if let Some(feedback) = self.gesture_feedback(theme) {
            return Some(feedback);
        }
        let lang = theme.lang;
        let done = self.topics.done.as_ref()?;
        let detail = pages::plugin_of(&self.at).is_some();
        let can_undo = self.has_topic_undo();
        let previous = (self.topics.visibility.show_previous || detail || self.at == old::LAYOUT) && self.problem.is_some();
        let message = if (previous || done.status_only()) && can_undo && done.stage != Stage::Missed {
            let prior = if done.undone || done.status_only() { self.topics.older.last()? } else { done };
            let action = format!("{} · {}", Word::PlaceBarPrevious.text(lang), prior.title);
            if previous { action.into() } else { format!("{} · {action}", self.topic_said(lang)?).into() }
        } else {
            self.topic_said(lang)?
        };
        if detail && self.show_field_notice() && !self.table_modal(cx) {
            return Some(said("topic-feedback", message, None, theme));
        }
        let this = cx.weak_entity();
        let undo = can_undo.then(|| {
            let label = if done.undone { Word::UndoMore } else { Word::UndoSetting };
            let table = self.table_button();
            let stamp = (detail || self.at == old::LAYOUT || self.next_turn().is_some())
                .then_some((self.undo_stamp, self.changes, self.reading.get()));
            let id = match (table, stamp) {
                (Some((serial, stamp, change)), _) => format!("undo-table-{serial}-{stamp}-{change}"),
                (_, Some((stamp, change, read))) => format!("undo-topic-{stamp}-{change}-{read}"),
                _ => "undo-topic".into(),
            };
            let keys = if detail && self.table_modal(cx) { "" } else { self.undo_keys(UndoOf::Topic, cx) };
            Button::undo(id, label.shared(lang), keys).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    if table == this.table_button() && stamp.is_none_or(|id| id == (this.undo_stamp, this.changes, this.reading.get())) {
                        this.undo_topic(window, cx);
                    }
                });
            })
        });
        if detail && (self.detail_note() || done.status_only() || self.table_modal(cx)) {
            return Some(super::body::status("topic-feedback", message, undo, theme));
        }
        Some(said("topic-feedback", message, undo, theme))
    }

    pub(super) fn topic_empty(&self, lang: Lang, cx: &Context<Self>) -> AnyElement {
        let (title, hint) = match self.at.as_ref() {
            PROVIDERS => (Word::NoHandlers, Some(crate::spec::text(lang, "装上支持 AI 审批代答、手机远控或审批钩子的插件后，会出现在这里", "Install plugins that support AI approval handling, phone remote approval, or approval hooks to manage them here"))),
            PERMISSIONS => (Word::NoPermissions, None),
            NETWORK => (Word::ReadFailed, None),
            _ => return div().into_any_element(),
        };
        let mut empty = Empty::new("nothing", EmptyKind::Nothing, title.shared(lang));
        if let Some(hint) = hint {
            empty = empty.hint(hint);
        }
        if self.at == PROVIDERS {
            let this = cx.weak_entity();
            empty = empty.action(Button::new("market", Word::BrowseMarket.shared(lang)).on_press(move |window, cx| {
                let _ = this.update(cx, |this, cx| this.enter(old::MARKET.into(), window, cx));
            }));
        }
        div().pt(unit(40.0)).child(empty).into_any_element()
    }
}
