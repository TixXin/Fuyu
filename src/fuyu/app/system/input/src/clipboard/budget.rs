use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
};

use app_system_base::clock::Clock;
use fuyu_system_input::clipboard::{BUDGET_MS, BUDGET_WINDOW_MS, LOAN_COST_MS};

use super::lock;

struct Spent {
    owner: String,
    ended: i64,
    cost: u32,
}

#[derive(Default)]
pub struct Budget(Mutex<VecDeque<Spent>>);

impl Budget {
    pub fn left(&self, owner: &str, now: i64) -> u32 {
        let mut spent = lock(&self.0);
        spent.retain(|one| now - one.ended < i64::from(BUDGET_WINDOW_MS));
        spent
            .iter()
            .filter(|one| one.owner == owner)
            .fold(BUDGET_MS, |left, one| left.saturating_sub(one.cost))
    }
}

pub struct Charge {
    budget: Arc<Budget>,
    clock: Arc<dyn Clock>,
    owner: String,
    since: i64,
}

impl Charge {
    pub fn start(budget: Arc<Budget>, clock: Arc<dyn Clock>, owner: &str) -> Self {
        let since = clock.steady_ms();
        Self {
            budget,
            clock,
            owner: owner.to_owned(),
            since,
        }
    }
}

impl Drop for Charge {
    fn drop(&mut self) {
        if self.owner.is_empty() {
            return;
        }
        let ended = self.clock.steady_ms();
        let held = u32::try_from(ended - self.since).unwrap_or(u32::MAX);
        lock(&self.budget.0).push_back(Spent {
            owner: std::mem::take(&mut self.owner),
            ended,
            cost: held.max(LOAN_COST_MS),
        });
    }
}
