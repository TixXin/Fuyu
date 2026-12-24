mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::sync::Arc;

use app_system_base::{
    Result, events::Events, fanout::Fanout, fanout::Outlet, subscription::Subscription,
};
use fuyu_system_machine::power::{Locked, SERVICE};
use serde_json::Value;

pub use service::PowerService;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Sleep,
    Wake,
    Lock,
    Unlock,
}

impl Change {
    fn event(self) -> &'static str {
        match self {
            Self::Sleep => "sleep",
            Self::Wake => "wake",
            Self::Lock => "lock",
            Self::Unlock => "unlock",
        }
    }
}

pub type Report = Box<dyn Fn(Change) + Send + Sync>;

pub trait Session: Send + Sync {
    fn is_locked(&self) -> Result<bool>;
    fn watch(&self, report: Report) -> Result<Subscription>;
}

pub struct PowerEvents {
    session: Arc<dyn Session>,
    changes: Fanout,
}

impl PowerEvents {
    pub fn new(session: Arc<dyn Session>, events: Arc<dyn Events>) -> Self {
        Self {
            session,
            changes: Fanout::new(SERVICE, events),
        }
    }

    pub fn is_locked(&self) -> Result<Locked> {
        let locked = self.session.is_locked()?;
        Ok(Locked { locked })
    }

    pub fn watch(&self, owner: &str) -> Result<Subscription> {
        let session = Arc::clone(&self.session);
        self.changes.subscribe(owner, move |outlet: Outlet| {
            session.watch(Box::new(move |change| {
                outlet.send(change.event(), Value::Null);
            }))
        })
    }
}

#[cfg(test)]
mod tests;
