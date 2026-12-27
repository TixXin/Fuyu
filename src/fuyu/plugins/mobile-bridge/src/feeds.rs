use fuyu_contracts_agents::approvals::{Approval, Closed, Grant};
use fuyu_contracts_agents::transcript::{Ask, Page};
use fuyu_contracts_agents::{Session, keep_awake};
use fuyu_contracts_planner::todos::Changed;
use fuyu_plugin::Cx;
use fuyu_plugin::api::{Caller, Failure};
use fuyu_system_relay::Shown;
use serde_json::json;

use crate::map::{add, take};
use crate::phone::{Arrived, KeptAwake, Message, PhoneSession, Tail, approval, counts, ended, fit};
use crate::services::{ApprovalsV1, RelayV1, TranscriptV1};
use crate::state::Watching;
use crate::{Act, MobileBridge};

const MAX_WATCHED: usize = 8;

type Key = (String, String);

impl MobileBridge {
    pub fn sessions_told(&mut self, sessions: Vec<Session>, cx: &mut Cx<Act>) {
        let told: Vec<PhoneSession> = sessions.iter().filter(|session| !session.archived).map(PhoneSession::of).collect();
        let before = self.run.sessions.replace(told);
        let told = self.run.sessions.as_deref().unwrap_or_default();
        let moved: Vec<Key> = told
            .iter()
            .filter(|session| before.as_ref().is_none_or(|before| !before.contains(session)))
            .map(|session| (session.provider.clone(), session.session_id.clone()))
            .collect();
        let changed = before.is_some_and(|before| before.len() != told.len() || before.iter().zip(told).any(|(old, new)| old.differs(new)));
        if changed {
            let counts = counts(told);
            self.emit("agents.changed", &counts, |_| true, cx);
        }
        for key in moved {
            if self.live.watching.iter().any(|watching| watching.is(&key)) {
                self.read_on(key, cx);
            }
        }
    }

    pub fn watch_session(&mut self, device: &str, agent: &str, session: &str, last: Option<u64>, cx: &mut Cx<Act>) {
        self.unwatch_session(device, agent, session);
        while self.live.watching.iter().filter(|watching| watching.device == device).count() >= MAX_WATCHED {
            let oldest = self.live.watching.iter().position(|watching| watching.device == device);
            oldest.map(|at| self.live.watching.remove(at));
        }
        let key = (agent.to_owned(), session.to_owned());
        self.live.watching.push(Watching { device: device.to_owned(), agent: key.0.clone(), session: key.1.clone(), last });
        self.read_on(key, cx);
    }

    pub fn unwatch_session(&mut self, device: &str, agent: &str, session: &str) {
        self.live.watching.retain(|watching| watching.device != device || watching.agent != agent || watching.session != session);
    }

    fn read_on(&mut self, key: Key, cx: &mut Cx<Act>) {
        if !add(&mut self.run.reading, key.clone()) {
            add(&mut self.run.read_again, key);
            return;
        }
        let transcripts = cx.service::<TranscriptV1>();
        let ask = Ask::new().with_agent(key.0.clone()).with_id(key.1.clone()).with_before(0);
        cx.run(async move { transcripts.page(Caller::default(), ask).await }, move |page| Act::ReadOn { key, page });
    }

    pub fn read(&mut self, key: Key, page: Result<Page, Failure>, cx: &mut Cx<Act>) {
        take(&mut self.run.reading, &key);
        if let Ok(page) = page {
            let newest = page.entries.last().map(|entry| entry.pos).unwrap_or_default();
            let mut due: Vec<(String, u64)> = Vec::new();
            for watching in self.live.watching.iter_mut().filter(|watching| watching.is(&key)) {
                match watching.last {
                    Some(last) if last < newest => due.push((watching.device.clone(), last)),
                    _ => {}
                }
                watching.last = Some(watching.last.unwrap_or_default().max(newest));
            }
            for (device, last) in due {
                let new = page.entries.iter().filter(|entry| entry.pos > last).cloned().map(Message::of).collect();
                let messages = fit(new, false).0;
                let next_cursor = messages.last().map(|message| message.seq.to_string());
                let tail = Tail { provider: key.0.clone(), session_id: key.1.clone(), mode: None, messages, next_cursor, has_more: None };
                self.emit("transcript.appended", &tail, |talk| talk.device == device, cx);
            }
        }
        if take(&mut self.run.read_again, &key) && self.live.watching.iter().any(|watching| watching.is(&key)) {
            self.read_on(key, cx);
        }
    }

    pub fn arrived(&mut self, one: Approval, cx: &mut Cx<Act>) {
        let (approvals, relay) = (cx.service::<ApprovalsV1>(), cx.service::<RelayV1>());
        let shown = Shown::new(one.id.clone(), one.digest.clone());
        cx.run(
            async move {
                let grant = approvals.grant(Caller::default(), ()).await.unwrap_or(Grant::None);
                (relay.number(Caller::default(), shown).await, grant)
            },
            move |(number, grant)| Act::ArrivedWith { one, number, grant },
        );
    }

    pub fn arrived_with(&mut self, one: &Approval, number: Result<u64, Failure>, grant: Grant, cx: &mut Cx<Act>) {
        let Ok(number) = number else { return };
        let at = cx.now_ms();
        self.note_number(number, one);
        self.emit("approvals.arrived", &Arrived { approval: approval(number, one, grant), at }, |_| true, cx);
        self.emit("agents.changed", &json!({ "approvals": true }), |_| true, cx);
    }

    pub fn approval_closed(&mut self, closed: &Closed, cx: &mut Cx<Act>) {
        let at = cx.now_ms();
        let numbers: Vec<u64> = self.live.numbers.iter().filter(|one| one.id == closed.id).map(|one| one.number).collect();
        self.live.numbers.retain(|one| one.id != closed.id);
        for number in numbers {
            self.emit("approvals.closed", &ended(number, closed, at), |_| true, cx);
        }
        self.emit("agents.changed", &json!({ "approvals": true }), |_| true, cx);
    }

    pub fn todos_changed(&mut self, changed: &Changed, cx: &mut Cx<Act>) {
        self.emit("todos.changed", changed, |_| true, cx);
    }

    pub fn awake_told(&mut self, status: keep_awake::Status, cx: &mut Cx<Act>) {
        let now = KeptAwake::of(status);
        if self.run.awake.replace(now).is_some_and(|before| before != now) {
            self.emit("desktop.keepAwake", &now, |_| true, cx);
        }
    }

    pub fn locked(&mut self, locked: bool, cx: &mut Cx<Act>) {
        self.emit("desktop.lock", &json!({ "locked": locked }), |_| true, cx);
    }
}
