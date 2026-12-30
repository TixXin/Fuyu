use app_kit::{Tone, toast::Toast};
use app_shell_core::arbiter::banner::Banner;
use futures::future::BoxFuture;
use gpui::{Context, FocusHandle, Window};

use super::{Island, now, trail::Drawn};
use crate::banner::answer_words;
use crate::host::{AnswerCard, AnswerDisplay, AnswerOutcome, AnswerReceipt, AnswerReply, AnswerState, Deed, TrailTarget};

const HELD_TRAILS: usize = 32;
const UNSENT: &str = "fuyu#trail-unsent";

#[derive(Default)]
pub(super) struct Sent {
    answers: Vec<AnswerState>,
    trails: Vec<TrailTarget>,
}

impl Sent {
    fn answer_to(&mut self, banner: &Banner) -> Option<&mut AnswerState> {
        self.answers.iter_mut().find(|state| state.card().matches(banner))
    }

    pub(super) fn phase(&self, banner: &Banner) -> Option<Option<AnswerOutcome>> {
        let state = self.answers.iter().find(|state| state.card().matches(banner))?;
        state.request().map(|_| state.outcome())
    }

    pub(super) fn queued(&self, banner: &Banner) -> bool {
        self.phase(banner) == Some(Some(AnswerOutcome::Queued))
    }

    pub(super) fn forget(&mut self, plugin: &str, id: &str) {
        self.answers.retain(|state| state.card().plugin() != plugin || state.card().id() != id);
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
    pub(super) fn answer_at(
        &mut self,
        plugin: &str,
        id: &str,
        index: usize,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(banner) = self.desk.banners().banner(plugin, id).cloned() else { return };
        if banner.buttons.get(index).is_none_or(|button| button.action != action) {
            return;
        }
        let Some(card) = AnswerCard::new(self.host.as_ref(), &banner) else {
            return self.press_unchecked(plugin, id, action, window, cx);
        };
        if let Some(state) = self.sent.answer_to(&banner)
            && let Some(request) = state.request().cloned()
            && state.outcome() != Some(AnswerOutcome::NotQueued)
        {
            if state.outcome() == Some(AnswerOutcome::Unknown) {
                let receipt = self.host.answer_status(&request, cx);
                self.took_receipt(&receipt, window, cx);
            }
            return;
        }
        if self.measured_card().is_none_or(|shown| !card.matches(shown)) {
            return self.press_unchecked(plugin, id, action, window, cx);
        }
        if self.sent.answer_to(&banner).is_none() {
            self.sent.forget(plugin, id);
            self.sent.answers.push(AnswerState::new(card));
        }
        let serial = self.shown.scroll.serial;
        let Some(state) = self.sent.answer_to(&banner) else { return };
        let tried = state.request().is_some();
        let Some(request) = state.begin(&banner, serial, &AnswerDisplay::new(), index, action) else { return };
        self.shown.put_question_away(cx.background_executor().now());
        match self.host.submit_answer(&request, cx) {
            AnswerReply::Unsupported if !tried => {
                self.sent.forget(plugin, id);
                self.press_unchecked(plugin, id, action, window, cx);
            }
            AnswerReply::Unsupported => {
                self.took_receipt(&request.receipt(AnswerOutcome::Stale), window, cx);
            }
            AnswerReply::Ready(receipt) => self.took_receipt(&receipt, window, cx),
            AnswerReply::Pending(wait) => {
                cx.spawn_in(window, async move |island, cx| {
                    let receipt = wait.wait().await;
                    drop(island.update_in(cx, |island, window, cx| island.took_receipt(&receipt, window, cx)));
                })
                .detach();
            }
        }
        cx.notify();
    }

    fn press_unchecked(&mut self, plugin: &str, id: &str, action: &str, window: &mut Window, cx: &mut Context<Self>) {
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

    fn took_receipt(&mut self, receipt: &AnswerReceipt, window: &mut Window, cx: &mut Context<Self>) {
        let request = receipt.request();
        let Some(state) = self.sent.answers.iter_mut().find(|state| state.request() == Some(request)) else { return };
        if state.record(receipt).is_none() {
            return;
        }
        cx.notify();
        let serial = self.shown.scroll.serial;
        let still_there = receipt.outcome() == AnswerOutcome::Queued
            && self.measured_card().is_some_and(|shown| request.matches_display(shown, serial, request.display()));
        if still_there {
            let told = self.desk.act(request.card().plugin(), request.card().id(), now(cx));
            self.hear(told, cx);
            self.changed(window, cx);
        }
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
