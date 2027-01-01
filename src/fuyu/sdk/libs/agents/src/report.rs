use fuyu_contracts_agents::{
    Session,
    approvals::{self, Approval, Decide},
    harness::{About, Answered, Harness as _, HarnessV1, Hooks, Joined},
};
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_base::timer::{TimerV1, Wait, retry_after};
use fuyu_system_relay::{LONGEST_BY_PHONE, code};

use crate::{
    card::{Card, Kind, Verdict},
    crew::agents,
    desk::{Act, Desk},
    files::Found,
    harness::Harness,
    sessions::is_helper,
};

const MOST_INPUT: usize = 64 * 1024;
const MOST_IN_FLIGHT: usize = 64;
const CALM_MS: u64 = 5_000;

/// One of the lists that go to the AI sessions plugin.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Part {
    Sessions,
    Cards,
    About,
}

#[derive(Default)]
pub(crate) struct Elsewhere {
    sessions: Delivery<Session>,
    cards: Delivery<Approval>,
    about: Delivery<About>,
    sent_ms: u64,
    later: bool,
}

#[derive(Default)]
struct Delivery<T> {
    confirmed: Option<Vec<T>>,
    confirmed_at: u64,
    sending: Option<Vec<T>>,
    in_flight: Vec<u64>,
    revision: u64,
    failures: u32,
    retry_at: Option<u64>,
}

fn only_goes_on(before: &Session, now: &Session) -> bool {
    if before == now {
        return true;
    }
    let mut same = before.clone();
    same.updated_ms = now.updated_ms;
    if is_helper(now) {
        same.detail.clone_from(&now.detail);
    }
    same == *now
}

#[derive(Debug, PartialEq, Eq)]
enum Landed {
    Settled,
    Retry(u64),
    Outdated,
}

impl<T: PartialEq + Clone> Delivery<T> {
    fn request(&mut self) {
        self.confirmed = None;
        self.confirmed_at = 0;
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
        if self.in_flight.len() >= MOST_IN_FLIGHT {
            self.in_flight.remove(0);
        }
        self.in_flight.push(self.revision);
        Some(self.revision)
    }

    fn last(&self) -> Option<&[T]> {
        self.sending.as_deref().or(self.confirmed.as_deref())
    }

    fn finish(&mut self, revision: u64, success: bool, now: u64) -> Landed {
        let tracked = self
            .in_flight
            .iter()
            .position(|&sent| sent == revision)
            .map(|at| self.in_flight.remove(at))
            .is_some();
        if self.revision != revision || self.sending.is_none() || self.retry_at.is_some() {
            if tracked && success && self.confirmed.is_some() && revision < self.confirmed_at {
                self.confirmed = None;
                return Landed::Outdated;
            }
            return Landed::Settled;
        }
        if success {
            self.confirmed = self.sending.take();
            self.confirmed_at = revision;
            self.failures = 0;
            return Landed::Settled;
        }
        self.failures = self.failures.saturating_add(1);
        let delay = retry_after(self.failures);
        self.retry_at = Some(now.saturating_add(delay));
        Landed::Retry(delay)
    }
}

impl Elsewhere {
    fn can_wait(&self, sessions: &[Session], now: u64) -> bool {
        let Some(last) = self.sessions.last() else { return false };
        now.saturating_sub(self.sent_ms) < CALM_MS
            && last != sessions
            && last.len() == sessions.len()
            && last.iter().zip(sessions).all(|(before, now)| only_goes_on(before, now))
    }

    pub(crate) fn request_all(&mut self) {
        self.sessions.request();
        self.cards.request();
        self.about.request();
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
        let cards: Vec<Approval> = self.cards.iter().map(|card| approval(card, H::AGENT, H::SHOWS_REASON)).collect();
        let now = cx.now_ms();
        if let Some(revision) = self.elsewhere.about.begin(&[self.about(cx)], now) {
            let (harness, about) = (cx.client::<HarnessV1>(), self.about(cx));
            cx.run(async move { harness.describe(Caller::default(), about).await }, move |result| {
                Act::Reported { what: Part::About, revision, success: result.is_ok() }
            });
        }
        if let Some(revision) = self.elsewhere.cards.begin(&cards, now) {
            let harness = cx.client::<HarnessV1>();
            cx.run(async move { harness.approvals(Caller::default(), cards.into()).await }, move |result| {
                Act::Reported { what: Part::Cards, revision, success: result.is_ok() }
            });
        }
        if self.elsewhere.can_wait(&self.sessions, now) {
            if !std::mem::replace(&mut self.elsewhere.later, true) {
                let timer = cx.service::<TimerV1>();
                let left = CALM_MS - now.saturating_sub(self.elsewhere.sent_ms);
                cx.run(async move { timer.wait(Caller::default(), Wait::new(left)).await }, |_| Act::Later);
            }
            return;
        }
        if let Some(revision) = self.elsewhere.sessions.begin(&self.sessions, now) {
            self.elsewhere.sent_ms = now;
            let harness = cx.client::<HarnessV1>();
            let list = self.sessions.clone();
            cx.run(async move { harness.put(Caller::default(), list.into()).await }, move |result| {
                Act::Reported { what: Part::Sessions, revision, success: result.is_ok() }
            });
        }
    }

    fn about(&self, cx: &Cx<Act>) -> About {
        let its = agents::<H>().into_iter().map(|agent| Joined::new(agent.to_owned(), H::name(agent).to_owned()));
        let hooks = match self.hooks {
            Found::Unknown => Hooks::Unknown,
            Found::Missing => Hooks::Missing,
            Found::Ours => Hooks::Ours,
            Found::Partial => Hooks::Partial,
            Found::Old => Hooks::Old,
            Found::Broken => Hooks::Broken,
            Found::Refused => Hooks::Refused,
        };
        let note = match self.hooks {
            _ if self.taken => "",
            Found::Old => "hooks.oldNote",
            Found::Refused => "hooks.refused",
            Found::Ours if H::TRUST_NOTE && !self.heard => "hooks.trust",
            Found::Ours if !self.kept.is_empty() => "hooks.keptNote",
            _ => "",
        };
        let note = if note.is_empty() { String::new() } else { cx.t(note).to_owned() };
        About::new(its.collect())
            .with_hooks(hooks)
            .with_busy(self.busy)
            .with_taken(self.taken)
            .with_note(note)
            .with_trouble(self.trouble.clone())
    }

    pub(crate) fn report_later(&mut self, cx: &mut Cx<Act>) {
        (self.elsewhere.later, self.elsewhere.sent_ms) = (false, 0);
        self.report(cx);
    }

    pub(crate) fn reported(&mut self, what: Part, revision: u64, success: bool, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let landed = match what {
            Part::Sessions => self.elsewhere.sessions.finish(revision, success, now),
            Part::Cards => self.elsewhere.cards.finish(revision, success, now),
            Part::About => self.elsewhere.about.finish(revision, success, now),
        };
        match landed {
            Landed::Settled => {}
            Landed::Outdated => self.report(cx),
            Landed::Retry(millis) => {
                let timer = cx.service::<TimerV1>();
                cx.run(async move { timer.wait(Caller::default(), Wait::new(millis)).await }, |_| Act::RetryReport);
            }
        }
    }

    pub(crate) fn remote(&mut self, decide: Decide, cx: &mut Cx<Act>) {
        let Some(card) = self.cards.iter_mut().find(|card| card.asked.id == decide.id) else {
            if self.is_ready() {
                self.answered(decide.id, Some(approvals::code::UNKNOWN.to_owned()), cx);
            } else {
                self.late.push(decide);
            }
            return;
        };
        let verdict = match decide.verdict {
            approvals::Verdict::Allow => Verdict::Allow,
            approvals::Verdict::Always => Verdict::Always,
            approvals::Verdict::AcceptEdits => Verdict::AcceptEdits,
            approvals::Verdict::HandBack => Verdict::HandBack,
            approvals::Verdict::Deny => Verdict::Deny,
            approvals::Verdict::Answers => Verdict::Answers,
            _ => return,
        };
        let answers = matches!(card.kind, Kind::Question(_)) == (verdict == Verdict::Answers);
        let whole = serde_json::to_string(&card.body.tool_input)
            .is_ok_and(|input| input.len() <= MOST_INPUT && (decide.phone.is_empty() || within_phone_limit(card, &input)));
        let by_phone = !decide.phone.is_empty() && verdict == Verdict::Allow;
        let kept = (card.feedback.clone(), card.kind.clone(), card.own);
        if matches!(verdict, Verdict::Allow | Verdict::Deny) && relay_allows_own(card) {
            card.own = false;
        }
        let refused = if card.asked.digest != decide.digest {
            Some(code::CHANGED)
        } else if card.sending {
            Some(approvals::code::SETTLED)
        } else if !matches!(verdict, Verdict::Deny | Verdict::HandBack) && !(answers && whole && (!by_phone || !card.own)) {
            Some(approvals::code::UNSUPPORTED)
        } else {
            card.feedback = decide.message;
            if let Kind::Question(questions) = &mut card.kind {
                for one in questions {
                    let said = decide.answers.get(&one.question).cloned().unwrap_or_default();
                    one.picked = one.options.iter().position(|choice| choice.label == said).into_iter().collect();
                    one.typed = if one.picked.is_empty() { said } else { String::new() };
                }
            }
            card.respond(verdict).is_none().then_some(approvals::code::UNSUPPORTED)
        };
        if let Some(why) = refused {
            (card.feedback, card.kind, card.own) = kept;
            return self.answered(decide.id, Some(why.to_owned()), cx);
        }
        self.decide(&decide.id, verdict, cx);
        if let Some(card) = self.card(&decide.id) {
            (card.feedback, card.kind, card.own) = kept;
        }
    }

    pub(crate) fn landed(&mut self, id: &str, verdict: Verdict, failure: Option<String>, cx: &mut Cx<Act>) {
        self.answered(id.to_owned(), failure.clone(), cx);
        self.decided(id, verdict, failure.as_deref(), cx);
    }

    pub(crate) fn answered(&mut self, id: String, failure: Option<String>, cx: &mut Cx<Act>) {
        let sessions = cx.client::<HarnessV1>();
        cx.send(async move {
            let _ = sessions.answered(Caller::default(), Answered::new(id).with_failure(failure)).await;
            Ok(())
        });
    }
}

fn relay_allows_own(card: &Card) -> bool {
    card.asked.channel == "approval"
        && card.asked.args.len() == 1
        && matches!(card.asked.args[0].as_str(), "opencode" | "mimo")
}

fn within_phone_limit(card: &Card, input: &str) -> bool {
    card.asked.body.len() <= LONGEST_BY_PHONE && input.len() <= MOST_INPUT
}

fn cut_bytes(text: &str, limit: usize) -> String {
    if text.len() <= limit {
        return text.to_owned();
    }
    let mut end = limit;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}…", &text[..end])
}

fn approval(card: &Card, family: &str, shows_reason: bool) -> Approval {
    let reason = card.body.tool_input["description"].as_str().filter(|_| shows_reason).unwrap_or_default();
    let input = serde_json::to_string(&card.body.tool_input).unwrap_or_default();
    let speaks = (card.words)(&card.body, Verdict::Allow, "").is_some();
    let can_decide = within_phone_limit(card, &input) && !speaks
        && (!card.own || matches!(card.kind, Kind::Question(_)) || relay_allows_own(card));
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
        .with_can_decide(can_decide)
        .with_input(cut_bytes(&input, MOST_INPUT))
        .with_at_ms(card.asked.arrived_ms)
        .with_deadline_ms(card.asked.deadline_ms)
        .with_questions(questions)
        .with_always(always)
        .with_reason(reason.to_owned())
        .with_accept_edits(card.kind == Kind::Plan && !card.own)
}

#[cfg(test)]
mod tests {
    use fuyu_system_relay::Asked;
    use serde_json::json;

    use super::*;
    use crate::hook::Body;

    #[test]
    fn unconfirmed_snapshots_retry_independently_and_old_answers_do_not_confirm_new_data() {
        let mut reports = Elsewhere::default();
        let first = reports.sessions.begin(&[], 0).unwrap();
        let cards = reports.cards.begin(&[], 0).unwrap();
        assert_eq!(reports.sessions.finish(first, false, 0), Landed::Retry(5_000));
        assert_eq!(reports.cards.finish(cards, false, 1), Landed::Retry(5_000));
        assert!(reports.sessions.confirmed.is_none());
        assert!(reports.cards.confirmed.is_none());
        assert!(reports.sessions.begin(&[], 4_999).is_none());
        let retry = reports.sessions.begin(&[], 5_000).unwrap();
        assert_eq!(reports.sessions.finish(retry, false, 5_000), Landed::Retry(10_000));
        let sent = reports.cards.begin(&[], 5_001).unwrap();
        assert_eq!(reports.cards.finish(sent, true, 5_001), Landed::Settled);
        assert!(reports.cards.begin(&[], 20_000).is_none());
        let new = [Session::default()];
        let last = reports.sessions.begin(&new, 5_002).unwrap();
        assert_eq!(reports.sessions.finish(retry, true, 5_003), Landed::Settled);
        assert!(reports.sessions.confirmed.is_none());
        assert_eq!(reports.sessions.finish(last, true, 5_004), Landed::Settled);
        assert_eq!(reports.sessions.confirmed.as_deref(), Some(new.as_slice()));
        reports.request_all();
        assert!(reports.sessions.begin(&new, 5_005).is_some());
        assert!(reports.cards.begin(&[], 5_005).is_some());
    }

    #[test]
    fn an_older_in_flight_snapshot_finishing_after_a_newer_confirmation_triggers_resend() {
        let mut delivery = Delivery::<Approval>::default();
        let shown = [Approval::new().with_id("1".to_owned())];
        let older = delivery.begin(&shown, 0).unwrap();
        let empty = delivery.begin(&[], 1).unwrap();
        assert_eq!(delivery.finish(empty, true, 2), Landed::Settled);
        assert_eq!(delivery.confirmed.as_deref(), Some([].as_slice()));
        assert_eq!(delivery.finish(older, true, 3), Landed::Outdated);
        assert!(delivery.confirmed.is_none());
        assert!(delivery.begin(&[], 4).is_some());
    }

    #[test]
    fn phone_limit_checks_full_request_body_and_cuts_input_by_utf8_bytes() {
        let medium = "中".repeat(21_000);
        let body = json!({
            "session_id": "s",
            "tool_name": "Write",
            "tool_input": { "content": medium }
        })
        .to_string();
        assert!(body.len() > LONGEST_BY_PHONE);
        let asked = Asked::new()
            .with_id("1".to_owned())
            .with_channel("approval".to_owned())
            .with_args(vec!["claudeCode".to_owned()])
            .with_body(body)
            .with_digest("d".to_owned());
        let card = Card::read(asked, Body::read).unwrap();
        let reported = approval(&card, "claudeCode", false);
        assert!(!reported.can_decide);
        let huge = json!({ "content": "中".repeat(30_000) }).to_string();
        let clipped = cut_bytes(&huge, MOST_INPUT);
        assert!(clipped.ends_with('…'));
        assert!(clipped.len() <= MOST_INPUT + '…'.len_utf8());
    }
}
