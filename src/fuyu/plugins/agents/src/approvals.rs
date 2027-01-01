use std::future::poll_fn;
use std::sync::Arc;
use std::task::Poll;

use fuyu_contracts_agents::{
    approvals::{Approval, Approvals, ApprovalsV1, Closed, Decide, Grant, Reason, Verdict, code},
    harness::{Answered, HarnessV1},
};
use fuyu_plugin::api::{BoxFuture, Caller};
use fuyu_plugin::{Cx, Failure, sort_few};
use fuyu_system_relay::{Shown, Vouch};

use crate::serve::{Server, Shared, lock};
use crate::{Act, Agents};

pub struct Waiting {
    pub verdict: Verdict,
    pub result: Option<Option<String>>,
}

struct Held {
    shared: Shared,
    id: String,
}

impl Drop for Held {
    fn drop(&mut self) {
        lock(&self.shared).waiting.remove(&self.id);
    }
}

fn refused(code: &str) -> Failure {
    Failure::new(code, "the answer was not given to the agent")
}

type Reply<'a, T> = BoxFuture<'a, Result<T, Failure>>;

impl Server {
    pub(crate) async fn cards_of(&self, plugin: String, cards: Vec<Approval>) -> Result<(), Failure> {
        let mut kept = Vec::new();
        for card in cards {
            let vouch = Vouch::new(card.agent.clone(), plugin.clone());
            if self.relay.holds(Caller::default(), vouch).await? {
                kept.push(card);
            }
        }
        self.handle.post(Act::Cards(plugin, kept));
        Ok(())
    }

    pub(crate) fn heard(&self, plugin: &str, answered: Answered) {
        let mut mirror = lock(&self.shared);
        let other = mirror
            .cards
            .entries()
            .iter()
            .any(|(by, cards)| by != plugin && cards.iter().any(|card| card.id == answered.id));
        if other {
            return;
        }
        let Some(waiting) = mirror.waiting.get_mut(&answered.id) else {
            self.handle.post(Act::CardAnswered(answered));
            return;
        };
        let (verdict, failed) = (waiting.verdict, answered.failure.is_some());
        waiting.result = Some(answered.failure);
        if !failed {
            mirror.decided.insert(answered.id, verdict);
        }
        self.handle.post(Act::Wake);
    }

    fn waits(&self) -> Vec<Approval> {
        let mut all: Vec<Approval> = lock(&self.shared).cards.entries().iter().flat_map(|(_, cards)| cards).cloned().collect();
        sort_few(&mut all, |a, b| (a.at_ms, &a.id).cmp(&(b.at_ms, &b.id)));
        all
    }

    async fn answer(self: &Server, caller: Caller, decide: Decide) -> Result<(), Failure> {
        if !self.relay.is_phone(Caller::default(), ()).await? {
            return Err(refused(code::UNSUPPORTED));
        }
        if !matches!(decide.verdict, Verdict::Allow | Verdict::Deny) {
            return Err(refused(code::NOT_USER));
        }
        let id = decide.id.clone();
        let found = self.waits().into_iter().find(|card| card.id == id).ok_or_else(|| refused(code::UNKNOWN))?;
        if found.digest != decide.digest {
            return Err(refused(code::CHANGED));
        }
        {
            let mut mirror = lock(&self.shared);
            if mirror.waiting.get(&id).is_some() {
                return Err(refused(code::SETTLED));
            }
            mirror.waiting.insert(id.clone(), Waiting { verdict: decide.verdict, result: None });
        }
        let held = Held { shared: Arc::clone(&self.shared), id };
        let phone = if decide.verdict == Verdict::Allow {
            let shown = Shown::new(decide.id.clone(), decide.digest.clone());
            self.relay.by_phone(Caller::default(), shown).await?
        } else {
            String::new()
        };
        let origin = caller.path.first().map(ToString::to_string).unwrap_or_default();
        self.handle.post(Act::Ask(decide.with_origin(origin).with_phone(phone.clone())));
        let result = poll_fn(|_| {
            let mirror = lock(&held.shared);
            match mirror.waiting.get(&held.id).and_then(|waiting| waiting.result.clone()) {
                Some(result) => Poll::Ready(result),
                None => Poll::Pending,
            }
        })
        .await;
        if result.is_none() && !phone.is_empty() {
            self.handle.post(Act::ByPhone(phone, found.tool));
        }
        result.map_or(Ok(()), |why| Err(refused(&why)))
    }
}

impl Approvals for Server {
    fn list(&self, _caller: Caller, (): ()) -> Reply<'_, Vec<Approval>> {
        Box::pin(std::future::ready(Ok(self.waits())))
    }

    fn grant(&self, _caller: Caller, (): ()) -> Reply<'_, Grant> {
        Box::pin(async {
            let is_phone = self.relay.is_phone(Caller::default(), ()).await?;
            Ok(if is_phone { Grant::Allow } else { Grant::None })
        })
    }

    fn decide(&self, caller: Caller, decide: Decide) -> Reply<'_, ()> {
        Box::pin(self.answer(caller, decide))
    }
}

impl Agents {
    pub(crate) fn ask_holder(&mut self, decide: Decide, cx: &mut Cx<Act>) {
        cx.publish(HarnessV1::decide(), &decide);
    }

    pub(crate) fn cards(&mut self, plugin: String, cards: Vec<Approval>, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        let (before, gone) = {
            let mut mirror = lock(&self.shared);
            let before = mirror.cards.remove(&plugin).unwrap_or_default();
            let gone: Vec<Closed> = before
                .iter()
                .filter(|old| !cards.iter().any(|card| card.id == old.id))
                .map(|old| {
                    let verdict = mirror.decided.remove(&old.id);
                    let reason = match verdict {
                        Some(_) => Reason::Decided,
                        None if now >= old.deadline_ms => Reason::Timeout,
                        None => Reason::AnsweredElsewhere,
                    };
                    Closed::new().with_id(old.id.clone()).with_reason(reason).with_verdict(verdict)
                })
                .collect();
            if !cards.is_empty() {
                mirror.cards.insert(plugin, cards.clone());
            }
            (before, gone)
        };
        for card in cards.iter().filter(|card| !before.iter().any(|old| old.id == card.id)) {
            cx.publish(ApprovalsV1::arrived(), card);
        }
        for closed in &gone {
            cx.publish(ApprovalsV1::closed(), closed);
        }
    }
}
