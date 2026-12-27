use std::sync::Arc;

use app_system_base::{
    Result, clock,
    contract::{Caller, Out},
    flow::{Flow, hold},
    reply::owner,
    subscription::Subscription,
};
use fuyu_system_machine::power::{Awake, KeepAwake};

const REASON_CHARS: usize = 120;

pub trait Wakefulness: Send + Sync {
    fn keep(&self, display: bool, reason: &str) -> Result<Subscription>;
}

pub struct Awakes(Arc<dyn Wakefulness>);

impl Awakes {
    pub fn new(system: Arc<dyn Wakefulness>) -> Self {
        Self(system)
    }

    pub fn watch(&self, caller: &Caller, wish: KeepAwake, out: Out<Awake>) -> Flow {
        let system = Arc::clone(&self.0);
        let reason = described(owner(caller), &wish.reason);
        hold(move || {
            let (held, problem) = match system.keep(wish.display, &reason) {
                Ok(held) => (Some(held), None),
                Err(error) => (None, Some(error.message)),
            };
            let _ = out.send(&Awake::new()
                .with_held(held.is_some())
                .with_since_ms(clock::wall_ms().unsigned_abs())
                .with_problem(problem));
            Ok(held.unwrap_or_else(|| Subscription::new(|| {})))
        })
    }
}

fn described(plugin: &str, reason: &str) -> String {
    let whole = ["Fuyu", plugin, reason]
        .into_iter()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    let plain = whole.chars().filter(|letter| !letter.is_control());
    plain.take(REASON_CHARS).collect()
}

#[cfg(test)]
#[path = "awake_tests.rs"]
mod tests;
