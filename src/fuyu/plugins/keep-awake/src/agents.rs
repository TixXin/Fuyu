use fuyu_contracts_agents::{Session, Status};
use fuyu_plugin::service;

const STALE_MS: u64 = 2 * 60 * 60 * 1_000;

service! {
    pub trait Agents as AgentsV1 = "agents/v1" {
        async fn sessions(()) -> Vec<Session>;
        state sessions -> Vec<Session>;
    }
}

pub fn busy(sessions: &[Session], now_ms: u64) -> bool {
    sessions.iter().any(|session| {
        let at_work = matches!(session.status, Status::Working | Status::Waiting);
        at_work && !session.ended && now_ms.saturating_sub(session.updated_ms) < STALE_MS
    })
}
