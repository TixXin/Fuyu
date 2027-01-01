use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::{Cx, api::Caller};
use fuyu_system_base::timer::{At, TimerV1};

use crate::{
    crew::agents,
    desk::{Act, Desk},
    harness::Harness,
    hook::Body,
    host::in_orca,
    sessions,
};

const LEFT_WAITING_MS: u64 = 3_600_000;
const SILENT_MS: u64 = 600_000;
const LOST_MS: u64 = 3_600_000;
pub const ALARM: &str = "stale";

fn waits_for_itself(session: &Session) -> bool {
    Body { last_assistant_message: session.reply_end.clone(), ..Body::default() }.waits_for_itself()
}

fn last_moves(sessions: &[Session]) -> Vec<u64> {
    let of_helpers = |id: &str| {
        let working = sessions.iter().filter(|one| one.parent_id == id && one.status == Status::Working && !one.ended);
        working.map(|one| one.updated_ms).max().unwrap_or(0)
    };
    sessions.iter().map(|one| one.updated_ms.max(of_helpers(&one.id))).collect()
}

impl<H: Harness> Desk<H> {
    pub(crate) fn upkeep(&mut self, cx: &mut Cx<Act>) {
        let now = cx.now_ms();
        for card in &self.cards {
            let session = sessions::find(&mut self.sessions, &card.body.session_id, now);
            session.status = Status::Waiting;
            session.ended = false;
        }
        let mut next: Option<u64> = None;
        let mut quiet = Vec::new();
        let moves = last_moves(&self.sessions);
        for (session, moved) in self.sessions.iter_mut().zip(moves) {
            if !agents::<H>().contains(&session.agent.as_str()) {
                H::AGENT.clone_into(&mut session.agent);
            }
            let carded = self.cards.iter().any(|card| card.body.session_id == session.id);
            let left = !carded && !session.ended && session.status == Status::Waiting && in_orca(session);
            let runs = !session.ended && session.status == Status::Working && !waits_for_itself(session);
            let lost = moved.saturating_add(LOST_MS);
            if runs && sessions::is_helper(session) && now >= lost {
                session.status = Status::Idle;
                session.ended = true;
                session.stale = false;
                continue;
            }
            let due = match (left, runs) {
                (true, _) => session.updated_ms.saturating_add(LEFT_WAITING_MS),
                (_, true) => moved.saturating_add(SILENT_MS),
                _ => {
                    session.stale = false;
                    continue;
                }
            };
            let stale = now >= due;
            if runs && stale && !session.stale {
                quiet.push(session.id.clone());
            }
            session.stale = stale;
            let due = match stale {
                true if !(runs && sessions::is_helper(session)) => continue,
                true => lost,
                false => due,
            };
            next = Some(next.map_or(due, |known| known.min(due)));
        }
        if let Some(at_ms) = next
            && self.alarm.is_none_or(|known| at_ms < known || known <= now)
        {
            self.alarm = next;
            let timer = cx.service::<TimerV1>();
            let at = At::new(ALARM.to_owned(), at_ms.try_into().unwrap_or(i64::MAX));
            cx.send(async move {
                let _ = timer.at(Caller::default(), at).await;
                Ok(())
            });
        }
        if !quiet.is_empty() {
            self.look_again(&quiet, cx);
        }
    }
}
