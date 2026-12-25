use fuyu_contracts_agents::Status;
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_base::timer::{At, TimerV1};

use crate::{
    crew::agents,
    desk::{Act, Desk},
    harness::Harness,
    host::in_orca,
    sessions,
};

const LEFT_WAITING_MS: u64 = 3_600_000;
pub const ALARM: &str = "stale";

impl<H: Harness> Desk<H> {
    pub(crate) fn upkeep(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        for card in &self.cards {
            let session = sessions::find(&mut self.sessions, &card.body.session_id, now);
            session.status = Status::Waiting;
            session.ended = false;
        }
        let mut next: Option<u64> = None;
        for session in &mut self.sessions {
            if !agents::<H>().contains(&session.agent.as_str()) {
                H::AGENT.clone_into(&mut session.agent);
            }
            let carded = self.cards.iter().any(|card| card.body.session_id == session.id);
            let left = !carded && !session.ended && session.status == Status::Waiting && in_orca(session);
            let due = session.updated_ms.saturating_add(LEFT_WAITING_MS);
            session.stale = left && now >= due;
            if left && !session.stale {
                next = Some(next.map_or(due, |known| known.min(due)));
            }
        }
        if let Some(at_ms) = next
            && next != self.alarm
        {
            let timer = cx.service::<TimerV1>();
            let at = At { id: ALARM.to_owned(), at_ms: at_ms.try_into().unwrap_or(i64::MAX), notice: None };
            cx.send(async move {
                let _ = timer.at(Caller::default(), at).await;
                Ok(())
            });
        }
        self.alarm = next;
    }
}
