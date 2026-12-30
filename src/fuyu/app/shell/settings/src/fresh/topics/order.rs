use std::{rc::Rc, sync::Arc, time::Duration};

use app_kit::input::{EditorFocus, editor_focus};
use gpui::{Context, SharedString, Window};

use super::{Before, Done, FreshSettings, Stage, UndoOf, pages};
use crate::{Word, fresh::{places::PlaceStep, plugin_beside::CommandStep, plugin_edit::FieldStep}};

pub(in crate::fresh) enum BesideStep {
    Place(PlaceStep),
    Command(CommandStep),
}

impl Done {
    fn ordered(&self) -> bool {
        matches!(self.from, Some(Before::Field(_) | Before::Beside(_)))
    }

    pub(super) fn status_only(&self) -> bool {
        if self.stage != Stage::Saved { return false; }
        match &self.from {
            Some(Before::Field(None)) => true,
            Some(Before::Field(Some(step))) => step.needs_options(),
            Some(Before::Beside(step)) => match step.as_ref() {
                BesideStep::Command(command) => !command.confirmed(),
                BesideStep::Place(place) => !place.confirmed(),
            },
            _ => false,
        }
    }
}

impl FreshSettings {
    fn next_detail(&self) -> Option<&Done> {
        let done = self.topics.done.as_ref()?;
        let next = if done.undone || done.status_only() { self.topics.older.last()? } else { done };
        (next.page == self.at).then_some(next)
    }

    pub(super) fn detail_note(&self) -> bool {
        self.next_detail().is_some_and(Done::ordered)
    }

    pub(super) fn field_note(&self, key: &str) -> bool {
        self.topics.done.iter().chain(&self.topics.older)
            .any(|done| done.key == key && matches!(done.from, Some(Before::Field(_))))
    }

    pub(super) fn field_notice(&mut self, key: &str, title: &SharedString, stage: Stage) -> bool {
        let Some(done) = self.topics.done.as_mut().filter(|done|
            done.page == self.at && done.key == key && matches!(done.from, Some(Before::Field(_)))) else { return false };
        if let Stage::Saving(_) = stage {
            done.stage = stage;
            done.title = title.clone();
        }
        true
    }

    pub(super) fn show_field_notice(&self) -> bool {
        self.topics.done.as_ref().is_some_and(|done| !done.undone && done.stage == Stage::Saved
            && matches!(done.from, Some(Before::Field(Some(_)))) && self.current_field_notice())
    }

    pub(in crate::fresh) fn pending_detail(&self, serial: u64) -> bool {
        self.topics.done.iter().chain(&self.topics.older)
            .any(|done| done.page == self.at && done.stage == Stage::Saving(serial) && done.ordered())
    }

    pub(in crate::fresh) fn beside_writing(&self, key: &str) -> bool {
        self.topics.done.iter().chain(&self.topics.older).any(|done| {
            done.key == key && matches!(done.stage, Stage::Saving(_)) && matches!(done.from, Some(Before::Beside(_)))
        })
    }

    pub(in crate::fresh) fn begin_beside(&mut self, key: SharedString, title: SharedString, step: BesideStep, cx: &mut Context<Self>) {
        self.changes += 1;
        self.problem = None;
        let serial = self.changes;
        self.remember_as(key, title, Some(Before::Beside(Rc::new(step))), Stage::Saving(serial), cx);
    }

    fn remove_detail(&mut self, stamp: u64) {
        let topics = &mut self.topics;
        if topics.done.as_ref().is_some_and(|done| done.stamp == stamp) {
            topics.done = topics.older.pop();
            self.undid(UndoOf::Topic);
        } else if let Some(index) = topics.older.iter().position(|done| done.stamp == stamp) {
            topics.older.remove(index);
            self.next_undo_stamp();
        }
    }

    pub(in crate::fresh) fn field_answer(
        &mut self, serial: u64, changed: bool, step: Option<Arc<FieldStep>>, reverting: bool, cx: &mut Context<Self>,
    ) {
        let Some(done) = self.topics.done.iter_mut().chain(&mut self.topics.older)
            .find(|done| done.stage == Stage::Saving(serial) && matches!(done.from, Some(Before::Field(_)))) else { return };
        let stamp = done.stamp;
        if changed && !reverting {
            done.from = Some(Before::Field(step));
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(Duration::from_secs(30)).await;
                let _ = this.update(cx, |this, cx| {
                    if this.topics.done.iter().chain(&this.topics.older)
                        .any(|done| done.stamp == stamp && done.stage == Stage::Saved) {
                        this.remove_detail(stamp);
                        cx.notify();
                    }
                });
            }).detach();
        }
        self.detail_answer(serial, changed, reverting, cx);
    }

    pub(in crate::fresh) fn detail_answer(&mut self, serial: u64, changed: bool, reverting: bool, cx: &mut Context<Self>) {
        let topics = &mut self.topics;
        let current = |done: &Done| done.page == self.at && done.stage == Stage::Saving(serial) && done.ordered();
        let top = topics.done.as_ref().is_some_and(current);
        let Some(done) = topics.done.iter_mut().chain(&mut topics.older).find(|done| current(done)) else { return };
        let stamp = done.stamp;
        match (changed, reverting) {
            (true, false) => {
                done.stage = Stage::Saved;
                if !top && done.status_only() {
                    self.remove_detail(stamp);
                }
            }
            (false, true) => done.stage = Stage::Missed,
            (true, true) if top => {
                done.undone = true;
                done.stage = Stage::Saved;
                done.from = None;
                self.undid(UndoOf::Topic);
            }
            _ => self.remove_detail(stamp),
        }
        cx.notify();
    }

    pub(super) fn detail_blocked(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.table_modal(cx) || !matches!(editor_focus(window, cx), EditorFocus::Floor | EditorFocus::Control)
    }

    pub(super) fn detail_ready(&self) -> Option<bool> {
        if self.topics.visibility.busy() || self.topics.done.iter().chain(&self.topics.older)
            .any(|done| matches!(done.stage, Stage::Saving(_) | Stage::Writing(_))) {
            return Some(false);
        }
        let Some(done) = self.next_detail() else {
            return self.topics.done.as_ref().filter(|done| done.status_only()).map(|_| false);
        };
        let ready = match done.from.as_ref()? {
            Before::Field(step) => step.as_ref().is_some_and(|step| self.field_ready(&done.key, step)),
            Before::Beside(step) => self.beside_ready(&done.key, step),
            _ => return None,
        };
        Some(ready && self.plugin_edit.has_read(self.reading.get()))
    }

    fn beside_ready(&self, key: &SharedString, step: &BesideStep) -> bool {
        let Some(plugin) = pages::plugin_of(&self.at) else { return false };
        self.loaded && match step {
            BesideStep::Command(command) => command.current(self, plugin, key),
            BesideStep::Place(place) => place.current(self, plugin, key),
        }
    }

    pub(super) fn undo_detail(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(done) = self.next_detail() else { return false };
        let stamp = done.stamp;
        let key = done.key.clone();
        let title = done.title.clone();
        let started = match &done.from {
            Some(Before::Field(Some(step))) => self.undo_field(key, step.clone(), window, cx),
            Some(Before::Beside(step)) if self.beside_control(&key, cx) => {
                let step = step.clone();
                match step.as_ref() {
                    BesideStep::Command(command) => self.undo_command(command, title.clone(), window, cx),
                    BesideStep::Place(place) => self.undo_place(place, title.clone(), window, cx),
                }
            }
            Some(Before::Beside(_)) => false,
            _ => return false,
        };
        if started {
            self.problem = None;
            if let Some(done) = self.topics.done.as_mut().filter(|done| done.stamp == stamp) {
                done.stage = Stage::Saving(self.changes);
            } else if self.topics.older.last().is_some_and(|done| done.stamp == stamp) {
                self.topics.done = self.topics.older.pop();
                if let Some(done) = self.topics.done.as_mut() {
                    done.stage = Stage::Saving(self.changes);
                }
            }
            self.next_undo_stamp();
            self.show_beside(window, cx);
        } else {
            self.say_problem_of(&title, Word::UndoFailed, Word::PluginUndoCheck.text(app_kit::Theme::of(cx).lang), cx);
        }
        cx.notify();
        true
    }
}
