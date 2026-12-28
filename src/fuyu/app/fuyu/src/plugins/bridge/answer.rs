use std::sync::{Arc, Weak};

use app_kernel::{AnswerOutcome as Intake, AnswerTicket, Kernel, PluginRecord, PluginState};
use app_shell_core::arbiter::banner::{Banner, Closed};
use app_shell_ui::{AnswerCard, AnswerOutcome, AnswerReply, AnswerRequest, Island};
use futures::{FutureExt, select_biased};
use fuyu_api::Point;
use gpui::App;

use super::{At, Bridge, convert};

#[cfg(test)]
mod tests;

const MAX_ATTEMPTS: usize = 64;

pub(in crate::plugins) struct Answers {
    kernel: Weak<Kernel>,
    owner: Option<PluginState>,
    buttons: Box<[Option<Choice>]>,
    legacy: bool,
    attempts: Vec<Attempt>,
}

struct Choice {
    action: String,
    after_reading: bool,
}

struct Attempt {
    request: AnswerRequest,
    ticket: AnswerTicket,
}

fn outcome(value: Intake) -> AnswerOutcome {
    match value {
        Intake::NotQueued => AnswerOutcome::NotQueued,
        Intake::Unknown => AnswerOutcome::Unknown,
        Intake::Queued => AnswerOutcome::Queued,
        Intake::Stale => AnswerOutcome::Stale,
    }
}

fn location(card: &AnswerCard) -> At {
    At::new(card.plugin(), Point::Banner, card.id())
}

fn owner(kernel: &Kernel, plugin: &str) -> Option<PluginState> {
    match kernel.plugin_states().remove(plugin)? {
        PluginRecord::Installed(state) => Some(state),
        PluginRecord::Unknown => None,
    }
}

impl Answers {
    fn new(banner: &Banner, kernel: &Arc<Kernel>) -> Self {
        let buttons = banner.buttons.iter().map(|button| {
            (!button.disabled && !button.busy && !button.action.is_empty()).then(|| Choice {
                action: button.action.clone(),
                after_reading: button.after_reading,
            })
        }).collect();
        Self {
            kernel: Arc::downgrade(kernel),
            owner: owner(kernel, &banner.plugin),
            buttons,
            legacy: false,
            attempts: Vec::new(),
        }
    }

    fn original_kernel(&self, bridge: &Bridge) -> Option<Arc<Kernel>> {
        bridge.kernel().filter(|kernel| self.kernel.ptr_eq(&Arc::downgrade(kernel)))
    }

    fn same_owner(&self, kernel: &Kernel, plugin: &str) -> bool {
        self.owner.as_ref().is_some_and(|original| {
            owner(kernel, plugin).and_then(|now| original.same_package(&now)) == Some(true)
        })
    }

    fn matches(&self, request: &AnswerRequest, read: bool) -> bool {
        self.buttons.get(request.index()).and_then(Option::as_ref).is_some_and(|button| {
            button.action == request.action() && (!button.after_reading || read)
        })
    }

    fn status(&self, request: &AnswerRequest) -> Option<AnswerOutcome> {
        self.attempts.iter().rev().find(|attempt| &attempt.request == request)
            .map(|attempt| outcome(attempt.ticket.outcome()))
    }

    fn latest(&self) -> Option<Intake> {
        self.attempts.last().map(|attempt| attempt.ticket.outcome())
    }

    fn can_submit(&self) -> bool {
        !self.legacy && self.attempts.len() < MAX_ATTEMPTS
            && matches!(self.latest(), None | Some(Intake::NotQueued))
    }

    fn submit(&mut self, kernel: &Kernel, request: &AnswerRequest, cx: &App) -> AnswerReply {
        let card = request.card();
        let ticket = kernel.answer_ticket(card.plugin(), card.id(), card.revision(), request.index());
        ticket.submit();
        self.attempts.push(Attempt { request: request.clone(), ticket: ticket.clone() });
        let now = ticket.outcome();
        if now != Intake::Unknown {
            return AnswerReply::Ready(request.receipt(outcome(now)));
        }
        let (mut send, pending) = request.pending();
        let request = request.clone();
        cx.background_executor().spawn(async move {
            let result = select_biased! {
                _ = send.cancellation().fuse() => return,
                result = ticket.wait().fuse() => result,
            };
            let _ = send.send(request.receipt(outcome(result)));
        }).detach();
        pending
    }
}

impl Bridge {
    pub(in crate::plugins) fn offer_answers(&self, at: &At, island: &Island, kernel: &Arc<Kernel>) {
        if let Some(banner) = island.desk().banners().banner(&at.plugin, &at.surface.id)
            && banner.is_request() && banner.revision != 0
            && let Some(drawn) = self.drawn.borrow_mut().get_mut(at)
            && drawn.revision == banner.revision && drawn.answers.is_none()
        {
            self.read.borrow_mut().remove(at);
            drawn.answers = Some(Box::new(Answers::new(banner, kernel)));
        }
    }

    pub(super) fn submit_request(&self, request: &AnswerRequest, cx: &App) -> AnswerReply {
        let card = request.card();
        if card.plugin().is_empty() || card.plugin() == crate::ring::FUYU {
            return AnswerReply::Unsupported;
        }
        let stale = || AnswerReply::Ready(request.receipt(AnswerOutcome::Stale));
        let at = location(card);
        let mut drawn = self.drawn.borrow_mut();
        let Some(answers) = drawn.get_mut(&at).filter(|seen| seen.revision == card.revision())
            .and_then(|seen| seen.answers.as_mut()) else { return stale() };
        if let Some(status) = answers.status(request) {
            return AnswerReply::Ready(request.receipt(status));
        }
        if !answers.can_submit() || !self.active(&at) || self.failed.borrow().contains(&at)
            || self.pending_banners.borrow().contains_key(&at)
            || !answers.matches(request, self.read.borrow().contains(&at))
        {
            return stale();
        }
        let Some(kernel) = answers.original_kernel(self) else { return stale() };
        answers.submit(&kernel, request, cx)
    }

    pub(super) fn request_status(&self, request: &AnswerRequest) -> AnswerOutcome {
        let card = request.card();
        let drawn = self.drawn.borrow();
        let Some(answers) = drawn.get(&location(card)).filter(|seen| seen.revision == card.revision())
            .and_then(|seen| seen.answers.as_ref()) else { return AnswerOutcome::Stale };
        answers.status(request).unwrap_or(AnswerOutcome::Unknown)
    }

    pub(super) fn close_request(&self, card: &AnswerCard, why: Closed, cx: &mut App) {
        let at = location(card);
        let drawn = self.drawn.borrow();
        let Some(answers) = drawn.get(&at).filter(|seen| seen.revision == card.revision())
            .and_then(|seen| seen.answers.as_ref()) else { return };
        let status = answers.latest();
        if why == Closed::Acted && status != Some(Intake::Queued) {
            return;
        }
        if let Some(kernel) = answers.original_kernel(self) {
            if status != Some(Intake::Stale) && answers.same_owner(&kernel, card.plugin()) {
                kernel.finish_banner(card.plugin(), card.id(), card.revision(), convert::closed(why));
            } else {
                kernel.retire_banner(card.plugin(), card.id(), card.revision());
            }
        }
        drop(drawn);
        if self.pending_banners.borrow().get(&at) == Some(&card.revision()) {
            self.pending_banners.borrow_mut().remove(&at);
        }
        self.release_drawn_banner(&at, cx);
    }

    pub(super) fn legacy_press_revision(&self, at: &At) -> Option<u64> {
        let mut drawn = self.drawn.borrow_mut();
        let seen = drawn.get_mut(at)?;
        if let Some(answers) = &mut seen.answers {
            if !answers.attempts.is_empty() {
                return None;
            }
            answers.legacy = true;
        }
        Some(seen.revision)
    }

    pub(super) fn accepts_legacy_close(&self, at: &At, why: Closed) -> bool {
        self.drawn.borrow().get(at).and_then(|seen| seen.answers.as_ref())
            .is_none_or(|answers| answers.attempts.is_empty() && (why != Closed::Acted || answers.legacy))
    }
}
