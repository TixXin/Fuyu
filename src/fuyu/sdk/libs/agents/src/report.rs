use fuyu_contracts_agents::{
    Session,
    approvals::{self, Approval, Decide},
    harness::{Answered, Harness as _, HarnessV1},
};
use fuyu_plugin::{
    Cx,
    api::Caller,
    view::{Banner, Level, Tone, icon},
};
use fuyu_system_base::timer::{TimerV1, Wait, retry_after};
use fuyu_system_relay::code;

use crate::{
    card::{Card, Kind, Verdict},
    desk::{Act, Desk},
    harness::Harness,
    hook::cut,
    jumps::SAID_MS,
};

const MOST_INPUT: usize = 64 * 1024;

#[derive(Default)]
pub(crate) struct Elsewhere {
    sessions: Delivery<Session>,
    cards: Delivery<Approval>,
    deciding: Vec<(String, String)>,
}

#[derive(Default)]
struct Delivery<T> {
    confirmed: Option<Vec<T>>,
    sending: Option<Vec<T>>,
    revision: u64,
    failures: u32,
    retry_at: Option<u64>,
}

impl<T: PartialEq + Clone> Delivery<T> {
    fn request(&mut self) {
        self.confirmed = None;
        self.sending = None;
        self.retry_at = None;
        self.failures = 0;
        self.revision = self.revision.wrapping_add(1);
    }

    fn begin(&mut self, list: &[T], now: u64) -> Option<u64> {
        match &self.sending {
            Some(sending) if sending.as_slice() == list => {
                if self.retry_at.is_none_or(|at| now < at) {
                    return None;
                }
            }
            None if self.confirmed.as_deref() == Some(list) => return None,
            _ => self.failures = 0,
        }
        self.sending = Some(list.to_vec());
        self.retry_at = None;
        self.revision = self.revision.wrapping_add(1);
        Some(self.revision)
    }

    fn finish(&mut self, revision: u64, success: bool, now: u64) -> Option<u64> {
        if self.revision != revision || self.sending.is_none() || self.retry_at.is_some() {
            return None;
        }
        if success {
            self.confirmed = self.sending.take();
            self.failures = 0;
            return None;
        }
        self.failures = self.failures.saturating_add(1);
        let delay = retry_after(self.failures);
        self.retry_at = Some(now.saturating_add(delay));
        Some(delay)
    }
}

impl Elsewhere {
    pub(crate) fn request_all(&mut self) {
        self.sessions.request();
        self.cards.request();
    }
}

impl<H: Harness> Desk<H> {
    fn mark(&mut self, cx: &mut Cx<Act>) {
        let off = |key| cx.setting::<Option<bool>>(key) == Some(false);
        let (done, waiting) = (off("doneNotice"), off("waitingNotice"));
        for session in &mut self.sessions {
            session.quiet_done = done;
            session.quiet_waiting = waiting;
            session.carded = self.cards.iter().any(|card| card.body.session_id == session.id);
        }
    }

    pub(crate) fn report(&mut self, cx: &mut Cx<Act>) {
        self.mark(cx);
        let cards: Vec<Approval> = self.cards.iter().map(|card| approval(card, H::AGENT)).collect();
        let now = cx.now_ms();
        if let Some(revision) = self.elsewhere.cards.begin(&cards, now) {
            let harness = cx.client::<HarnessV1>();
            cx.run(async move { harness.approvals(Caller::default(), cards.into()).await }, move |result| {
                Act::Reported { cards: true, revision, success: result.is_ok() }
            });
        }
        if let Some(revision) = self.elsewhere.sessions.begin(&self.sessions, now) {
            let harness = cx.client::<HarnessV1>();
            let list = self.sessions.clone();
            cx.run(async move { harness.put(Caller::default(), list.into()).await }, move |result| {
                Act::Reported { cards: false, revision, success: result.is_ok() }
            });
        }
    }

    pub(crate) fn reported(&mut self, cards: bool, revision: u64, success: bool, cx: &mut Cx<Act>) {
        let delay = if cards {
            self.elsewhere.cards.finish(revision, success, cx.now_ms())
        } else {
            self.elsewhere.sessions.finish(revision, success, cx.now_ms())
        };
        if let Some(millis) = delay {
            let timer = cx.service::<TimerV1>();
            cx.run(async move { timer.wait(Caller::default(), Wait::new(millis)).await }, |_| Act::RetryReport);
        }
    }

    pub(crate) fn remote(&mut self, decide: Decide, cx: &mut Cx<Act>) {
        let Some(card) = self.cards.iter_mut().find(|card| card.asked.id == decide.id) else { return };
        let verdict = match decide.verdict {
            approvals::Verdict::Allow => Verdict::Allow,
            approvals::Verdict::Always => Verdict::Always,
            approvals::Verdict::Deny => Verdict::Deny,
            approvals::Verdict::Answers => Verdict::Answers,
            _ => return,
        };
        let answers = matches!(card.kind, Kind::Question(_)) == (verdict == Verdict::Answers);
        let whole = serde_json::to_string(&card.body.tool_input).is_ok_and(|input| input.len() <= MOST_INPUT);
        let kept = (card.feedback.clone(), card.kind.clone());
        let refused = if card.asked.digest != decide.digest {
            Some(code::CHANGED)
        } else if card.sending {
            Some(approvals::code::SETTLED)
        } else if verdict != Verdict::Deny && !(answers && whole) {
            Some(approvals::code::UNSUPPORTED)
        } else {
            card.feedback = decide.message;
            if let Kind::Question(questions) = &mut card.kind {
                for one in questions {
                    one.typed = decide.answers.get(&one.question).cloned().unwrap_or_default();
                    one.picked.clear();
                }
            }
            card.respond(verdict).is_none().then_some(approvals::code::UNSUPPORTED)
        };
        if let Some(why) = refused {
            (card.feedback, card.kind) = kept;
            return self.answered(decide.id, Some(why.to_owned()), cx);
        }
        self.elsewhere.deciding.push((decide.id.clone(), decide.phone));
        self.decide(&decide.id, verdict, cx);
        if let Some(card) = self.card(&decide.id) {
            (card.feedback, card.kind) = kept;
        }
    }

    pub(crate) fn landed(&mut self, id: &str, verdict: Verdict, failure: Option<String>, cx: &mut Cx<Act>) {
        let Some(at) = self.elsewhere.deciding.iter().position(|(one, _)| one == id) else {
            return self.decided(id, verdict, failure, cx);
        };
        let (_, phone) = self.elsewhere.deciding.remove(at);
        if failure.is_none() && verdict == Verdict::Allow && !phone.is_empty() {
            self.tell_who(id, &phone, cx);
        }
        self.answered(id.to_owned(), failure.clone(), cx);
        let before = self.trouble.clone();
        self.decided(id, verdict, failure, cx);
        self.trouble = before;
    }

    fn tell_who(&mut self, id: &str, phone: &str, cx: &mut Cx<Act>) {
        let Some(tool) = self.card(id).map(|card| card.body.tool_name.clone()) else { return };
        let said = Banner::new()
            .with_title(cx.tf("card.byPhone", &[("phone", &phone), ("tool", &tool)]))
            .with_icon(icon("smartphone").source.into())
            .with_tone(Tone::Accent)
            .with_level(Level::Active)
            .with_ttl_ms(SAID_MS);
        cx.banner("jump", &said);
    }

    pub(crate) fn answered(&mut self, id: String, failure: Option<String>, cx: &mut Cx<Act>) {
        let sessions = cx.client::<HarnessV1>();
        cx.send(async move {
            let _ = sessions.answered(Caller::default(), Answered::new(id).with_failure(failure)).await;
            Ok(())
        });
    }
}

fn approval(card: &Card, family: &str) -> Approval {
    let input = serde_json::to_string(&card.body.tool_input).unwrap_or_default();
    let (kind, questions) = match &card.kind {
        Kind::Tool => (approvals::Kind::Tool, Vec::new()),
        Kind::Plan => (approvals::Kind::Plan, Vec::new()),
        Kind::Question(asked) => {
            let question = |one: &crate::card::Question| approvals::Question::new()
                .with_question(one.question.clone())
                .with_header(one.header.clone())
                .with_multi(one.multi)
                .with_custom(true)
                .with_options(one
                    .options
                    .iter()
                    .map(|choice| approvals::Choice::new().with_label(choice.label.clone()).with_description(choice.description.clone()))
                    .collect());
            (approvals::Kind::Question, asked.iter().map(question).collect())
        }
    };
    let always = if card.has_rules() {
        card.rules().into_iter().map(|(tool, rule)| format!("{tool}({rule})")).collect()
    } else {
        Vec::new()
    };
    Approval::new()
        .with_id(card.asked.id.clone())
        .with_digest(card.asked.digest.clone())
        .with_agent(card.asked.args.first().map_or(family, String::as_str).to_owned())
        .with_session(card.body.session_id.clone())
        .with_folder(card.body.cwd.clone())
        .with_host(String::new())
        .with_kind(kind)
        .with_tool(card.body.tool_name.clone())
        .with_can_decide(input.len() <= MOST_INPUT)
        .with_input(cut(&input, MOST_INPUT).0)
        .with_at_ms(card.asked.arrived_ms)
        .with_deadline_ms(card.asked.deadline_ms)
        .with_questions(questions)
        .with_always(always)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unconfirmed_snapshots_retry_independently_and_old_answers_do_not_confirm_new_data() {
        let mut reports = Elsewhere::default();
        let first = reports.sessions.begin(&[], 0).unwrap();
        let cards = reports.cards.begin(&[], 0).unwrap();
        assert_eq!(reports.sessions.finish(first, false, 0), Some(5_000));
        assert_eq!(reports.cards.finish(cards, false, 1), Some(5_000));
        assert!(reports.sessions.confirmed.is_none());
        assert!(reports.cards.confirmed.is_none());
        assert!(reports.sessions.begin(&[], 4_999).is_none());
        let retry = reports.sessions.begin(&[], 5_000).unwrap();
        assert_eq!(reports.sessions.finish(retry, false, 5_000), Some(10_000));
        let sent = reports.cards.begin(&[], 5_001).unwrap();
        assert!(reports.cards.finish(sent, true, 5_001).is_none());
        assert!(reports.cards.begin(&[], 20_000).is_none());
        let new = [Session::default()];
        let last = reports.sessions.begin(&new, 5_002).unwrap();
        assert_eq!(reports.sessions.finish(retry, true, 5_003), None);
        assert!(reports.sessions.confirmed.is_none());
        assert_eq!(reports.sessions.finish(last, true, 5_004), None);
        assert_eq!(reports.sessions.confirmed.as_deref(), Some(new.as_slice()));
        reports.request_all();
        assert!(reports.sessions.begin(&new, 5_005).is_some());
        assert!(reports.cards.begin(&[], 5_005).is_some());
    }
}
