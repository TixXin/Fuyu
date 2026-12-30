use std::{cell::Cell, rc::Rc};

use app_kit::{Tone, toast::Toast};
use gpui::{AnyWindowHandle, Context, Window};

use super::Island;
use crate::{PauseOutcome, PauseReceipt, PauseRequest, island::trail::Slot, words::Word};

const PROBLEM: &str = "fuyu#pause-problem";

#[derive(Clone)]
pub(in crate::island) struct PauseFrame {
    button: Rc<Cell<u64>>,
    window: AnyWindowHandle,
    frame: u64,
    pub(in crate::island) manual: bool,
}

impl PartialEq for PauseFrame {
    fn eq(&self, other: &Self) -> bool {
        self.window == other.window && Rc::ptr_eq(&self.button, &other.button)
    }
}

impl Eq for PauseFrame {}

impl PauseFrame {
    pub(in crate::island) fn draw(&self, slot: Slot) -> Self {
        if !matches!(slot, Slot::More(_)) {
            self.button.set(self.button.get().wrapping_add(1));
        }
        Self { frame: self.button.get(), ..self.clone() }
    }

    pub(in crate::island) fn latest(&self) -> bool {
        self.frame == self.button.get()
    }
}

#[derive(Default)]
pub(in crate::island) struct Pause {
    button: Rc<Cell<u64>>,
    window: Option<(AnyWindowHandle, bool)>,
    pending: Option<PauseRequest>,
    revision: u64,
    reading: bool,
    verify: bool,
    refresh: bool,
}

impl Pause {
    pub(super) fn saving(&self) -> bool {
        self.pending.is_some()
    }

    pub(super) fn retire_button(&mut self) {
        self.button = Rc::default();
    }

    pub(in crate::island) fn invalidate_read(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.reading = false;
    }
}

impl Island {
    pub(in crate::island) fn pause_frame(&self) -> Option<PauseFrame> {
        let (manual, _, _, saving) = self.reminders.button_state?;
        let pause = &self.reminders.pause;
        if saving || pause.saving() || self.is_hidden() || self.picture.is_some() {
            return None;
        }
        Some(PauseFrame {
            button: pause.button.clone(),
            window: self.window.get()?,
            frame: pause.button.get(),
            manual,
        })
    }

    pub(in crate::island) fn leave_pause(&mut self) {
        let pause = &mut self.reminders.pause;
        pause.refresh |= pause.reading || pause.saving();
        pause.window = None;
        pause.pending = None;
        pause.invalidate_read();
        pause.retire_button();
        self.recheck_trail();
        if self.is_saying(PROBLEM) {
            self.said = None;
        }
    }

    pub(in crate::island) fn track_pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.picture.is_some() || self.window.get().is_some_and(|owner| owner != window.window_handle()) {
            return;
        }
        let owner = (window.window_handle(), self.is_hidden());
        if self.reminders.pause.window.is_some_and(|old| old != owner) {
            self.leave_pause();
        }
        self.reminders.pause.window = Some(owner);
        if !self.is_hidden() && self.relay != Some(owner.0)
            && std::mem::take(&mut self.reminders.pause.refresh)
        {
            self.read_pause(window, cx);
        }
    }

    fn pause_window(&self, window: &Window) -> bool {
        let owner = window.window_handle();
        self.reminders.pause.window == Some((owner, self.is_hidden()))
            && (self.window.get() == Some(owner) || self.is_hidden() && self.relay == Some(owner))
            && self.picture.is_none()
    }

    pub(super) fn configured_pause(
        &mut self,
        manual: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let pause = &mut self.reminders.pause;
        if self.window.get().is_some_and(|owner| owner != window.window_handle()) {
            return self.away.paused;
        }
        if pause.reading || ((pause.verify || pause.saving()) && manual != self.away.paused) {
            if self.pause_window(window) {
                self.read_pause(window, cx);
            } else {
                self.reminders.pause.invalidate_read();
                self.reminders.pause.refresh = true;
            }
            self.away.paused
        } else {
            pause.invalidate_read();
            manual
        }
    }

    fn read_pause(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let pause = &mut self.reminders.pause;
        pause.invalidate_read();
        pause.reading = true;
        let revision = pause.revision;
        let read = self.host.read_notices_paused(cx);
        cx.spawn_in(window, async move |island, cx| {
            let current = read.await;
            drop(island.update_in(cx, |island, window, cx| {
                if !island.pause_window(window) || island.reminders.pause.revision != revision {
                    return;
                }
                island.reminders.pause.reading = false;
                if let Some(manual) = current {
                    island.reminders.pause.verify = true;
                    island.set_quiet(manual, window, cx);
                }
            }));
        }).detach();
    }

    pub(in crate::island) fn apply_pause(
        &mut self,
        original: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let request = PauseRequest::new(original, !original);
        let pause = &mut self.reminders.pause;
        pause.invalidate_read();
        pause.window = Some((window.window_handle(), false));
        pause.pending = Some(request.clone());
        pause.retire_button();
        let revision = pause.revision;
        self.sync_quiet_button(cx);
        cx.notify();
        let reply = self.host.set_notices_paused(request.clone(), cx);
        cx.spawn_in(window, async move |island, cx| {
            let receipt = reply.await;
            drop(island.update_in(cx, |island, window, cx| {
                if island.pause_window(window) && !island.is_hidden()
                    && island.reminders.pause.pending.as_ref() == Some(&request)
                {
                    island.pause_reply(request, revision, receipt, window, cx);
                }
            }));
        }).detach();
    }

    fn pause_reply(
        &mut self,
        request: PauseRequest,
        revision: u64,
        receipt: PauseReceipt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (outcome, current) = match receipt.outcome {
            _ if request != receipt.request => (PauseOutcome::Unconfirmed, None),
            PauseOutcome::Saved | PauseOutcome::Unchanged if receipt.current != Some(request.wanted()) => {
                (PauseOutcome::Unconfirmed, None)
            }
            PauseOutcome::Unconfirmed => (PauseOutcome::Unconfirmed, None),
            outcome => (outcome, receipt.current),
        };
        let pause = &mut self.reminders.pause;
        pause.pending = None;
        let newer = pause.revision != revision;
        pause.verify |= current.is_some() || outcome != PauseOutcome::Unavailable;
        if let Some(manual) = current.filter(|_| !newer) {
            self.set_quiet(manual, window, cx);
        } else {
            self.sync_quiet_button(cx);
            cx.notify();
            if current != Some(self.away.paused) || self.reminders.pause.reading {
                self.read_pause(window, cx);
            }
        }
        let problem = match outcome {
            PauseOutcome::Saved | PauseOutcome::Unchanged => return,
            PauseOutcome::Conflict => Word::PauseConflict,
            PauseOutcome::InvalidData => Word::PauseInvalid,
            PauseOutcome::Unavailable => Word::PauseUnavailable,
            PauseOutcome::WriteFailed => Word::PauseWriteFailed,
            PauseOutcome::Unconfirmed => Word::PauseUnconfirmed,
        };
        if self.is_hidden() || self.is_tucked() || self.is_open() || self.lists_more()
            || self.said.is_some() || self.shows_card() || self.popups.is_open()
            || self.resize.menu || self.shown.asking.is_some() || window.has_active_prompt()
        {
            return;
        }
        let text = problem.shared(Self::theme(cx).lang);
        self.say(Toast::new(PROBLEM, text).tone(Tone::Warn).icon("triangle-alert"), window, cx);
    }
}
