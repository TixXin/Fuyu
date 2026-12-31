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

impl LoginReceipt {
    fn confirmed(&self) -> Option<AtLogin> {
        match self.result {
            LoginOutcome::Saved | LoginOutcome::Unchanged => self.now,
            _ => None,
        }
    }
}

#[derive(Clone, Copy)]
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
    Queued { waiting_for: Option<LoginRequest> },
    Running,
    Finished { receipt: LoginReceipt, taken: bool },
}

struct Latest {
    request: LoginRequest,
    change: Change,
    phase: Phase,
}

struct Queue {
    item: Arc<dyn LoginItem>,
    latest: Option<Latest>,
}

impl Queue {
    fn register(&mut self, change: Change, waiting_for: Option<LoginRequest>) -> LoginRequest {
        let request = LoginRequest(Arc::new(()));
        self.latest = Some(Latest { request: request.clone(), change, phase: Phase::Queued { waiting_for } });
        request
    }

    fn current(&mut self, request: &LoginRequest) -> Option<&mut Latest> {
        self.latest.as_mut().filter(|latest| &latest.request == request)
    }

    fn phase(&mut self, request: &LoginRequest) -> Option<&mut Phase> {
        self.current(request).map(|latest| &mut latest.phase)
    }

    fn start(&mut self, request: &LoginRequest) -> Option<Change> {
        let latest = self.current(request)?;
        if !matches!(latest.phase, Phase::Queued { .. }) {
            return None;
        }
        latest.phase = Phase::Running;
        Some(latest.change)
    }

    fn finish(&mut self, item: &Arc<dyn LoginItem>, change: Change, mut receipt: LoginReceipt) -> LoginReceipt {
        if let Some(phase) = self.phase(&receipt.request) {
            *phase = Phase::Finished { receipt: receipt.clone(), taken: false };
            return receipt;
        }
        if Arc::ptr_eq(&self.item, item)
            && let Some(next) = &mut self.latest
            && let Phase::Queued { waiting_for } = &mut next.phase
        {
            if waiting_for.as_ref() == Some(&receipt.request) {
                if let Some(confirmed) = receipt.confirmed() {
                    *waiting_for = None;
                    next.change.expected = confirmed;
                } else {
                    let receipt = LoginReceipt { request: next.request.clone(), result: receipt.result.clone(), now: receipt.now };
                    next.phase = Phase::Finished { receipt, taken: false };
                }
            } else if receipt.result == LoginOutcome::Saved
                && !next.change.strict && next.change.expected == change.expected
            {
                next.change.expected = change.target();
            }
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

    pub fn open_settings(&self) -> bool {
        let item = self.queue().item.clone();
        item.open_settings()
    }

    pub fn begin(&self, from: AtLogin, on: bool) -> LoginRequest {
        self.queue().register(Change { expected: from, on, strict: false }, None)
    }

    pub fn begin_checked(&self, from: AtLogin, on: bool) -> LoginRequest {
        self.queue().register(Change { expected: from, on, strict: true }, None)
    }

    pub fn begin_after(&self, previous: &LoginRequest, on: bool) -> Option<LoginRequest> {
        let mut queue = self.queue();
        let last = queue.current(previous)?;
        if last.change.strict || last.change.on == on {
            return None;
        }
        let (expected, waiting_for) = match &last.phase {
            Phase::Queued { waiting_for } => (last.change.expected, waiting_for.clone()),
            Phase::Running => (last.change.expected, Some(previous.clone())),
            Phase::Finished { receipt, taken: false } => (receipt.confirmed()?, None),
            Phase::Finished { taken: true, .. } => return None,
        };
        Some(queue.register(Change { expected, on, strict: false }, waiting_for))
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
        self.save_traced(request).0
    }

    pub(crate) fn save_traced(&self, request: &LoginRequest) -> (LoginReceipt, bool) {
        let _system = self.system.lock().unwrap_or_else(PoisonError::into_inner);
        let item = {
            let mut queue = self.queue();
            if let Some(Phase::Finished { receipt, .. }) = queue.phase(request) {
                return (receipt.clone(), false);
            }
            queue.item.clone()
        };
        let before = item.now();
        let Some(change) = self.queue().start(request) else {
            let receipt = LoginReceipt { request: request.clone(), result: LoginOutcome::Superseded, now: before };
            return (receipt, false);
        };
        let (result, now) = change.apply(item.as_ref(), before);
        let wrote = result == LoginOutcome::Saved;
        let receipt = LoginReceipt { request: request.clone(), result, now };
        (self.queue().finish(&item, change, receipt), wrote)
    }
}
