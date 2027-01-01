use app_kit::{Tone, toast::Toast};
use app_shell_core::arbiter::banner::Banner;
use futures::future::BoxFuture;
use gpui::{Context, FocusHandle, Task, Window};

use super::{Island, now, trail::Drawn};
use crate::banner::{AnswerSlot, answer_words};
use crate::host::{
    AnswerCard, AnswerOutcome, AnswerReceipt, AnswerReply, AnswerRequest, AnswerState, AnswerWait,
    Deed, TrailTarget,
};

const HELD_TRAILS: usize = 32;
const UNSENT: &str = "fuyu#trail-unsent";

struct Attempt {
    state: AnswerState,
    wait: Option<Task<()>>,
    legacy: bool,
}

#[derive(Default)]
pub(super) struct Sent {
    answers: Vec<Attempt>,
    trails: Vec<TrailTarget>,
}

impl Sent {
    pub(super) fn answer_to(&self, banner: &Banner) -> Option<&AnswerState> {
        self.answers.iter().find(|a| a.state.card().matches(banner)).map(|a| &a.state)
    }

    fn original(&mut self, request: &AnswerRequest) -> Option<&mut Attempt> {
        self.answers.iter_mut().find(|a| a.state.request() == Some(request))
    }

    pub(super) fn locked(&self, banner: &Banner) -> bool {
        self.answer_to(banner).is_some_and(|state| !state.can_submit())
    }

    pub(super) fn phase(&self, banner: &Banner) -> Option<Option<AnswerOutcome>> {
        self.answer_to(banner).map(AnswerState::outcome)
    }

    pub(super) fn queued(&self, banner: &Banner) -> bool {
        self.phase(banner) == Some(Some(AnswerOutcome::Queued))
    }

    pub(super) fn finish(&mut self, banner: &Banner) -> bool {
        let Some(index) = self.answers.iter().position(|a| a.state.card().matches(banner)) else {
            return false;
        };
        self.answers.swap_remove(index).legacy
    }

    pub(super) fn reconcile(&mut self, desk: &app_shell_core::arbiter::desk::Desk) {
        self.answers.retain(|a| {
            let card = a.state.card();
            desk.banners().banner(card.plugin(), card.id()).is_some_and(|b| card.matches(b))
        });
    }

    pub(super) fn holds_trail(&self, target: &TrailTarget) -> bool {
        self.trails.contains(target)
    }

    fn hold_trail(&mut self, target: TrailTarget) {
        if self.trails.len() >= HELD_TRAILS {
            self.trails.remove(0);
        }
        self.trails.push(target);
    }
}

impl Island {
    pub(super) fn submit_slot(
        &mut self,
        slot: &AnswerSlot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(banner) = self.desk.banners().shown() else { return false };
        let Some(card) = self.request_card(banner) else {
            self.press_unchecked(&slot.plugin, &slot.id, &slot.button.action, window, cx);
            return true;
        };
        if !self.in_answer_window(window) || !slot.matches(banner, self.shown.scroll.serial)
            || (!slot.button.confirm.is_empty() && self.shown.asking.as_deref() != Some(slot))
        {
            return false;
        }
        let mut attempt = Attempt { state: AnswerState::new(card), wait: None, legacy: false };
        let previous = self.sent.answers.iter_mut().find(|a| a.state.card().matches(banner));
        let first = previous.is_none();
        let current = previous.unwrap_or(&mut attempt);
        let Some(request) = current.state.begin(
            banner, self.shown.scroll.serial, &self.shown.display, slot.index(), &slot.button.action,
        ) else { return false };
        if first {
            self.sent.answers.push(attempt);
        }
        self.shown.put_question_away(cx.background_executor().now());
        self.sync_targets(cx);
        cx.notify();
        let receipt = match self.host.submit_answer(&request, cx) {
            AnswerReply::Unsupported if first && self.original_display(&request, window) => {
                let Some(attempt) = self.sent.original(&request) else { return false };
                attempt.legacy = true;
                self.press_unchecked(&slot.plugin, &slot.id, &slot.button.action, window, cx);
                return true;
            }
            AnswerReply::Unsupported => request.receipt(AnswerOutcome::Stale),
            AnswerReply::Ready(receipt) => receipt,
            AnswerReply::Pending(wait) if wait.request() == &request => {
                self.listen_for_answer(wait, cx);
                return true;
            }
            AnswerReply::Pending(_) => request.receipt(AnswerOutcome::Unknown),
        };
        self.receive_answer(&request, receipt, window, cx);
        true
    }

    pub(super) fn request_card(&self, banner: &Banner) -> Option<AnswerCard> {
        if self.picture.is_some() {
            return None;
        }
        self.sent.answer_to(banner).map(|state| state.card().clone())
            .or_else(|| AnswerCard::new(self.host(), banner))
    }

    fn original_display(&self, request: &AnswerRequest, window: &Window) -> bool {
        self.in_answer_window(window) && self.measured_card().is_some_and(|banner| {
            request.matches_display(banner, self.shown.scroll.serial, &self.shown.display)
                && self.sent.answer_to(banner).and_then(AnswerState::request) == Some(request)
        })
    }

    fn listen_for_answer(&mut self, wait: AnswerWait, cx: &mut Context<Self>) {
        let request = wait.request().clone();
        let task = cx.spawn(async move |island, cx| {
            let original = wait.request().clone();
            let receipt = wait.wait().await;
            let handle = island.update(cx, |island, cx| {
                if island.record_answer(&original, receipt, cx) {
                    island.window.get()
                } else {
                    None
                }
            });
            let Ok(Some(handle)) = handle else { return };
            drop(handle.update(cx, |_, window, cx| {
                drop(island.update(cx, |island, cx| island.close_original(&original, window, cx)));
            }));
        });
        if let Some(attempt) = self.sent.original(&request) {
            attempt.wait = Some(task);
        }
    }

    fn record_answer(
        &mut self,
        request: &AnswerRequest,
        receipt: AnswerReceipt,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(attempt) = self.sent.original(request) else { return false };
        let receipt = if receipt.request() == request {
            receipt
        } else {
            request.receipt(AnswerOutcome::Unknown)
        };
        let Some(result) = attempt.state.record(&receipt) else { return false };
        attempt.wait = None;
        if !self.desk.banners().shown().is_some_and(|banner| request.card().matches(banner)) {
            return false;
        }
        if result == AnswerOutcome::NotQueued {
            self.shown.renew_input();
        }
        self.report_keys(cx);
        cx.notify();
        result == AnswerOutcome::Queued
    }

    fn receive_answer(
        &mut self,
        request: &AnswerRequest,
        receipt: AnswerReceipt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.record_answer(request, receipt, cx) {
            self.close_original(request, window, cx);
        }
    }

    fn close_original(&mut self, request: &AnswerRequest, window: &mut Window, cx: &mut Context<Self>) {
        if self.original_display(request, window) {
            self.acknowledge(request.card(), window, cx);
        }
    }

    pub(super) fn acknowledge(&mut self, card: &AnswerCard, window: &mut Window, cx: &mut Context<Self>) {
        let told = self.desk.act(card.plugin(), card.id(), now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(crate) fn check_answer(
        &mut self,
        serial: u64,
        request: &AnswerRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.report_keys(cx);
        if !self.in_answer_window(window) || self.shown.scroll.serial != serial {
            return;
        }
        let Some(banner) = self.measured_card() else { return };
        let Some(state) = self.sent.answer_to(banner) else { return };
        if state.request() != Some(request) || state.outcome() != Some(AnswerOutcome::Unknown)
            || banner.buttons.get(request.index()).is_none_or(|button| button.action != request.action())
        {
            return;
        }
        let receipt = self.host.answer_status(request, cx);
        self.receive_answer(request, receipt, window, cx);
    }

    pub(super) fn press_unchecked(&mut self, plugin: &str, id: &str, action: &str, window: &mut Window, cx: &mut Context<Self>) {
        let deed = Deed::BannerPressed {
            plugin: plugin.to_owned(),
            id: id.to_owned(),
            action: action.to_owned(),
        };
        self.tell(deed, cx);
        let told = self.desk.act(plugin, id, now(cx));
        self.hear(told, cx);
        self.changed(window, cx);
    }

    pub(super) fn await_trail(
        &mut self,
        drawn: Drawn,
        target: TrailTarget,
        receipt: Result<BoxFuture<'static, AnswerOutcome>, AnswerOutcome>,
        keyboard: Option<&FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let receipt = match receipt {
            Ok(receipt) => receipt,
            Err(AnswerOutcome::Unknown) => return self.sent.hold_trail(target),
            Err(AnswerOutcome::Stale) => return self.recheck_trail(),
            Err(AnswerOutcome::NotQueued) => return self.trail_unsent(window, cx),
            Err(AnswerOutcome::Queued) => return,
        };
        self.sent.hold_trail(target.clone());
        let keyboard = keyboard.cloned();
        cx.spawn_in(window, async move |island, cx| {
            let outcome = receipt.await;
            drop(island.update_in(cx, |island, window, cx| {
                if outcome == AnswerOutcome::Unknown {
                    return;
                }
                island.sent.trails.retain(|held| held != &target);
                match outcome {
                    AnswerOutcome::Stale => island.recheck_trail(),
                    AnswerOutcome::NotQueued => island.trail_unsent(window, cx),
                    AnswerOutcome::Queued
                        if drawn.in_more() && !island.is_open() && island.current_trail(&drawn, window, cx) =>
                    {
                        island.close_more(keyboard.as_ref(), window, cx);
                    }
                    _ => {}
                }
                cx.notify();
            }));
        })
        .detach();
    }

    fn trail_unsent(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let words = answer_words(Some(AnswerOutcome::NotQueued), Self::theme(cx).lang);
        self.say(Toast::new(UNSENT, words).tone(Tone::Warn).icon("triangle-alert"), window, cx);
    }
}
