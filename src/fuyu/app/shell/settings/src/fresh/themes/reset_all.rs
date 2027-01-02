use app_kit::Theme;
use gpui::{Context, Window};

use super::{FreshSettings, History, Worn, pages};
use crate::{
    LookError, Word,
    desk::reset_all::{Original, Outcome, Restore},
    fresh::{changes::Problem, try_update::TryUpdate, undo::{MOST, UndoOf}},
    row::say,
};

pub(super) struct Saved {
    proof: Box<Restore>,
    theme: Option<History>,
}

enum Request {
    Reset(Box<Original>),
    Undo(u64, Box<Restore>),
}

impl FreshSettings {
    fn reset_ready(&self) -> bool {
        self.loaded && self.flushing.is_none() && !self.asking_quit
            && self.stage.pending_edits == 0 && !self.worn.busy()
            && self.appearance.reset_idle()
    }

    fn reset_target(&self) -> Option<(u64, Original)> {
        if !self.reset_ready() || !pages::is_look(&self.at) || self.at == pages::TEXT {
            return None;
        }
        let original = Original::pending(self.known.look.snapshot()?, self.known.theme.latest.as_ref().ok()?).ok()??;
        Some((self.appearance.sides.visit, original))
    }

    pub(in crate::fresh) fn dress_changed(&self) -> bool {
        self.appearance.reset_original.is_some() && self.appearance.reset_original == self.reset_target()
    }

    fn saved_reset(&self) -> Option<&Saved> {
        self.dresses.last()?.prior.as_deref()
    }

    fn reset_expired(&self) -> bool {
        self.reset_ready() && !self.theme_waits() && self.saved_reset().is_some_and(|saved| {
            !self.known.look.snapshot().zip(self.known.theme.latest.as_ref().ok())
                .is_some_and(|(now, theme)| saved.proof.current(now, theme))
        })
    }

    pub(super) fn review_reset(&self, cx: &Context<Self>) {
        let next = self.reset_target();
        if self.appearance.reset_original == next && !self.reset_expired() {
            return;
        }
        cx.spawn(async move |this, cx| {
            this.try_update(cx, |this, cx| {
                if this.reset_expired() {
                    this.dresses.pop();
                    this.undid(UndoOf::Dress);
                    if this.problem.is_none() {
                        this.say_note(Word::TabLook.shared(Theme::of(cx).lang), Word::ThemeExpired, cx);
                    }
                }
                if this.appearance.reset_original != next && this.reset_target() == next {
                    this.appearance.reset_original = next;
                    cx.notify();
                }
            });
        }).detach();
    }

    pub(in crate::fresh) fn reset_dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.dress_changed() {
            return;
        }
        let Some((_, original)) = self.appearance.reset_original.take() else { return };
        self.send_reset(Request::Reset(Box::new(original)), window, cx);
    }

    pub(in crate::fresh) fn undo_dress(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.reset_ready() || !pages::is_tab(&self.at) {
            return;
        }
        let Some(stamp) = self.undos.dress_stamp() else { return };
        let Some(saved) = self.saved_reset() else { return };
        if !self.known.look.snapshot().zip(self.known.theme.latest.as_ref().ok())
            .is_some_and(|(now, theme)| saved.proof.current(now, theme))
        {
            self.reset_problem(&Outcome::Rejected(LookError::Conflict), true, cx);
            self.reload(cx);
            return;
        }
        self.send_reset(Request::Undo(stamp, saved.proof.clone()), window, cx);
    }

    fn send_reset(&mut self, request: Request, window: &mut Window, cx: &mut Context<Self>) {
        let undo = match &request {
            Request::Reset(_) => None,
            Request::Undo(stamp, _) => Some(*stamp),
        };
        let previous = self.known.look.shown.clone();
        let prior = undo.is_none() && self.theme_waits();
        let stamp = self.undo_stamp;
        let stack = self.appearance.reset_stack;
        self.changes += 1;
        let serial = self.changes;
        self.stage.pending_edits += 1;
        self.problem = None;
        self.show_tried(None, cx);
        self.save(
            move |source| match request {
                Request::Reset(original) => original.run(source, None),
                Request::Undo(_, proof) => proof.undo(source),
            },
            move |this, result, _, cx| {
                this.stage.pending_edits -= 1;
                let here = pages::is_tab(&this.at) && this.flushing.is_none()
                    && this.appearance.reset_stack == stack && this.undo_stamp == stamp && this.changes == serial;
                match result {
                    Outcome::Saved(proof) if here => {
                        let theme = prior.then(|| std::mem::take(&mut this.worn));
                        this.appearance.set_all_aside();
                        this.appearance.expire_font_face_undo();
                        this.expire_sidebar_font_face_undo();
                        this.dresses.push(Worn {
                            before: previous,
                            after: Default::default(),
                            prior: Some(Box::new(Saved { proof, theme })),
                        });
                        this.dresses.drain(..this.dresses.len().saturating_sub(MOST));
                        this.can_undo(UndoOf::Dress);
                    }
                    Outcome::Undone if undo.is_some() && this.undos.dress_stamp() == undo
                        && this.saved_reset().is_some() => {
                        let prior = this.dresses.pop().and_then(|step| step.prior);
                        this.undid(UndoOf::Dress);
                        this.appearance.expire_font_face_undo();
                        this.expire_sidebar_font_face_undo();
                        if here && let Some(history) = prior.and_then(|saved| saved.theme) {
                            this.worn = history;
                        }
                    }
                    Outcome::Saved(_) | Outcome::Undone | Outcome::Same => {}
                    _ if this.problem.is_none() => this.reset_problem(&result, undo.is_some(), cx),
                    _ => {}
                }
                if this.flushing.is_none() {
                    this.reload(cx);
                }
                cx.notify();
            },
            window, cx,
        );
        cx.notify();
    }

    fn reset_problem(&mut self, result: &Outcome, undo: bool, cx: &mut Context<Self>) {
        let lang = Theme::of(cx).lang;
        let why = match result {
            Outcome::Changed if undo => ("撤销后又有更改", "Changed again after undo."),
            Outcome::Changed => ("写入后又有更改", "Changed again after saving."),
            Outcome::Unverified if undo => ("已写入，未能确认撤销结果", "Undo written but unverified."),
            Outcome::Unverified => ("已写入，未能确认结果", "Written but unverified."),
            Outcome::Rejected(LookError::Conflict) if undo => ("别处已改，未撤销", "Changed elsewhere. Undo skipped."),
            Outcome::Rejected(LookError::Conflict) => ("别处已改，未重置", "Changed elsewhere. Reset skipped."),
            Outcome::Rejected(LookError::InvalidData) => ("原值有误，未写入", "Invalid settings. Nothing written."),
            Outcome::Rejected(LookError::Unavailable) => ("无法核对原值，未写入", "Cannot check original settings. Nothing written."),
            _ if undo => ("撤销失败，未写入", "Undo failed. Nothing written."),
            _ => ("重置失败，未写入", "Reset failed. Nothing written."),
        };
        self.problem = Some(Problem { what: Word::TabLook.shared(lang), why: say(why, lang), is_note: false });
        cx.notify();
    }
}
