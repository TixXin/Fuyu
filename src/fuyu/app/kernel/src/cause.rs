use std::{collections::VecDeque, sync::Arc};

use fuyu_api::{Caller, Click};
use tokio::time::{Duration, Instant};

const REMEMBERED: usize = 1024;
const BY_USER_FOR: Duration = Duration::from_secs(10);

tokio::task_local! {
    pub(crate) static SYSTEM_USER_AT: Option<Instant>;
}

pub(crate) fn user_at(by_user: bool) -> Option<Instant> {
    if !by_user {
        return None;
    }
    SYSTEM_USER_AT.try_with(|at| *at).unwrap_or_else(|_| Some(Instant::now()))
}

pub(crate) fn recent(at: Option<Instant>) -> bool {
    at.is_some_and(|at| at.elapsed() <= BY_USER_FOR)
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Cause {
    pub path: Vec<Arc<str>>,
    pub deadline: Option<Instant>,
    pub by_user: Option<Instant>,
    pub click: Option<Click>,
}

impl Cause {
    pub fn by_the_user() -> Self {
        Self {
            by_user: Some(Instant::now()),
            ..Self::default()
        }
    }

    pub fn by_a_press(seal: String) -> Self {
        Self {
            click: (!seal.is_empty()).then(|| Click::new(seal)),
            ..Self::by_the_user()
        }
    }

    pub fn caller(self) -> Caller {
        let by_user = self.is_by_user();
        let direct = by_user && self.path.len() == 1;
        Caller::new().with_by_user(by_user).with_click(self.click.filter(|_| direct)).with_path(self.path)
    }

    pub fn is_by_user(&self) -> bool {
        recent(self.by_user)
    }

    pub fn by(&self, plugin: &Arc<str>) -> Self {
        let mut next = self.clone();
        next.path.push(Arc::clone(plugin));
        next
    }

    pub fn until(mut self, limit: Instant) -> Self {
        self.deadline = Some(self.deadline.map_or(limit, |earlier| earlier.min(limit)));
        self
    }

    pub fn names(&self) -> Vec<String> {
        self.path.iter().map(|name| name.to_string()).collect()
    }

    pub fn circle(&self) -> String {
        let mut seen: Vec<&str> = Vec::new();
        for name in &self.path {
            if !seen.contains(&&**name) {
                seen.push(name);
            }
        }
        seen.join(" → ")
    }
}

#[derive(Default)]
pub(crate) struct Causes(VecDeque<(u64, Cause)>);

impl Causes {
    pub fn remember(&mut self, id: u64, cause: Cause) {
        if self.0.len() == REMEMBERED {
            self.0.pop_front();
        }
        self.0.push_back((id, cause));
    }

    pub fn of(&self, during: Option<u64>) -> Cause {
        during
            .and_then(|id| self.0.iter().rev().find(|(known, _)| *known == id))
            .map(|(_, cause)| cause.clone())
            .unwrap_or_default()
    }

    pub fn clear(&mut self) {
        self.0.clear();
    }
}
