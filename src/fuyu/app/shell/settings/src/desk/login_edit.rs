use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{AtLogin, LoginItem};

#[cfg(test)]
mod tests;

#[must_use]
#[derive(Clone, Debug)]
pub struct LoginRequest(Arc<()>);

impl PartialEq for LoginRequest {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

impl Eq for LoginRequest {}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoginOutcome {
    Saved,
    Unchanged,
    Superseded,
    Changed,
    Pending,
    Unread,
    Failed(String),
}

#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LoginReceipt {
    pub request: LoginRequest,
    pub result: LoginOutcome,
    pub now: Option<AtLogin>,
}

struct Change {
    expected: AtLogin,
    on: bool,
    strict: bool,
}

impl Change {
    fn target(&self) -> AtLogin {
        if self.on { AtLogin::On } else { AtLogin::Off }
    }

    fn apply(&self, item: &dyn LoginItem, before: Option<AtLogin>) -> (LoginOutcome, Option<AtLogin>) {
        let Some(current) = before else { return (LoginOutcome::Unread, None) };
        if current != self.expected && (self.strict || current != self.target()) {
            return (LoginOutcome::Changed, before);
        }
        if current == self.target() {
            return (LoginOutcome::Unchanged, before);
        }
        let written = item.set(self.on);
        let now = item.now();
        let result = match (written, now) {
            (Err(why), _) => LoginOutcome::Failed(why),
            (Ok(()), None) => LoginOutcome::Unread,
            (Ok(()), Some(at)) if at == self.target() => LoginOutcome::Saved,
            (Ok(()), Some(AtLogin::Blocked)) if self.on => LoginOutcome::Pending,
            (Ok(()), Some(at)) if at != current => LoginOutcome::Changed,
            (Ok(()), _) => LoginOutcome::Failed(String::new()),
        };
        (result, now)
    }
}

enum Phase {
    Queued(Change),
    Running,
    Finished { receipt: LoginReceipt, taken: bool },
}

struct Latest {
    request: LoginRequest,
    phase: Phase,
}

struct Queue {
    item: Arc<dyn LoginItem>,
    latest: Option<Latest>,
}

impl Queue {
    fn phase(&mut self, request: &LoginRequest) -> Option<&mut Phase> {
        self.latest.as_mut().filter(|latest| &latest.request == request).map(|latest| &mut latest.phase)
    }

    fn start(&mut self, request: &LoginRequest) -> Option<Change> {
        let phase = self.phase(request)?;
        let Phase::Queued(change) = std::mem::replace(phase, Phase::Running) else { return None };
        Some(change)
    }

    fn finish(&mut self, item: &Arc<dyn LoginItem>, change: Change, mut receipt: LoginReceipt) -> LoginReceipt {
        if let Some(phase) = self.phase(&receipt.request) {
            *phase = Phase::Finished { receipt: receipt.clone(), taken: false };
            return receipt;
        }
        if receipt.result == LoginOutcome::Saved
            && Arc::ptr_eq(&self.item, item)
            && let Some(Latest { phase: Phase::Queued(next), .. }) = &mut self.latest
            && !next.strict && next.expected == change.expected
        {
            next.expected = change.target();
        }
        receipt.result = LoginOutcome::Superseded;
        receipt
    }
}

pub struct LoginSaves {
    queue: Mutex<Queue>,
    system: Mutex<()>,
}

impl LoginSaves {
    pub fn new(item: Arc<dyn LoginItem>) -> Self {
        Self { queue: Mutex::new(Queue { item, latest: None }), system: Mutex::new(()) }
    }

    fn queue(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn install(&self, item: Arc<dyn LoginItem>) {
        let mut queue = self.queue();
        if Arc::ptr_eq(&queue.item, &item) {
            return;
        }
        queue.latest = None;
        let old = std::mem::replace(&mut queue.item, item);
        drop(queue);
        drop(old);
    }

    pub(super) fn set(&self, on: bool) -> Result<(), String> {
        let _system = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        let item = self.queue().item.clone();
        item.set(on)
    }

    pub fn now(&self) -> Option<AtLogin> {
        let _system = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        let item = self.queue().item.clone();
        item.now()
    }

    pub fn begin(&self, from: AtLogin, on: bool) -> LoginRequest {
        self.register(Change { expected: from, on, strict: false })
    }

    pub fn begin_checked(&self, from: AtLogin, on: bool) -> LoginRequest {
        self.register(Change { expected: from, on, strict: true })
    }

    fn register(&self, change: Change) -> LoginRequest {
        let request = LoginRequest(Arc::new(()));
        self.queue().latest = Some(Latest { request: request.clone(), phase: Phase::Queued(change) });
        request
    }

    pub fn is_current(&self, request: &LoginRequest) -> bool {
        self.queue().phase(request).is_some()
    }

    pub fn take(&self, receipt: &LoginReceipt) -> bool {
        let mut queue = self.queue();
        let Some(Phase::Finished { receipt: saved, taken }) = queue.phase(&receipt.request) else { return false };
        if *taken || *saved != *receipt {
            return false;
        }
        *taken = true;
        true
    }

    pub fn save(&self, request: &LoginRequest) -> LoginReceipt {
        let _system = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        let item = {
            let mut queue = self.queue();
            if let Some(Phase::Finished { receipt, .. }) = queue.phase(request) {
                return receipt.clone();
            }
            queue.item.clone()
        };
        let before = item.now();
        let Some(change) = self.queue().start(request) else {
            return LoginReceipt { request: request.clone(), result: LoginOutcome::Superseded, now: before };
        };
        let (result, now) = change.apply(item.as_ref(), before);
        let receipt = LoginReceipt { request: request.clone(), result, now };
        self.queue().finish(&item, change, receipt)
    }
}
