use std::{
    fmt::Arguments,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll},
};

use fuyu_api::{BoxFuture, Caller, Failure, MESSAGE_LIMIT, Outbound, Parts, SmallMap, Wire, method_budget_ms};
use serde_json::value::RawValue;

const BUDGET_MS: u32 = 30_000;
const LARGEST: usize = MESSAGE_LIMIT - 4096;
const TURN_LARGEST: usize = 15 << 20;

#[derive(Default)]
pub(crate) struct Queue {
    pub next: u64,
    pub out: Vec<Outbound>,
    pub clocks: SmallMap<u64, ()>,
    pub listeners: SmallMap<u64, (Option<u64>, Parts)>,
    pub answers: SmallMap<u64, Result<Vec<u8>, Failure>>,
    sent: usize,
}

impl Queue {
    pub fn take(&mut self) -> Vec<Outbound> {
        self.sent = 0;
        std::mem::take(&mut self.out)
    }

    fn room(&mut self, what: Arguments<'_>, size: usize) -> Result<(), Failure> {
        let why = if size > LARGEST {
            format!("{what} is {size} bytes, and one message can hold {LARGEST}")
        } else if self.sent + size > TURN_LARGEST {
            format!("{what} is {size} bytes, and this turn already sends {} of {TURN_LARGEST}", self.sent)
        } else {
            self.sent += size;
            return Ok(());
        };
        let failure = Failure::new(Failure::TOO_LARGE, why);
        eprintln!("not sent: {failure}");
        Err(failure)
    }

    pub fn change(&mut self, surface: &fuyu_api::Surface, list: Option<&str>) {
        if self.out.iter().any(|message| matches!(message,
            Outbound::Changed { surface: known, list: old } if known == surface && (old.is_none() || old.as_deref() == list)
        )) {
            return;
        }
        if list.is_none() {
            self.out.retain(|message| !matches!(message, Outbound::Changed { surface: known, .. } if known == surface));
        }
        self.out.push(Outbound::Changed { surface: surface.clone(), list: list.map(str::to_owned) });
    }

    pub fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }

    pub fn answer(&mut self, id: u64, result: Result<Vec<u8>, Failure>) {
        if self.listeners.get(&id).is_some() {
            self.answers.insert(id, result);
        }
    }
}

#[derive(Clone, Default)]
pub(crate) struct Origin(Arc<Mutex<Option<u64>>>);

impl Origin {
    pub fn get(&self) -> Option<u64> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, during: Option<u64>) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = during;
    }
}

#[derive(Clone, Default)]
pub(crate) struct Link {
    queue: Arc<Mutex<Queue>>,
    pub origin: Origin,
    pub clock: crate::clock::Clock,
}

impl Link {
    pub fn lock(&self) -> MutexGuard<'_, Queue> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, message: Outbound) {
        let mut queue = self.lock();
        let fits = match &message {
            Outbound::Done { body, .. } => queue.room(format_args!("an answer"), body.get().len()),
            Outbound::Part { body, .. } => queue.room(format_args!("one part of an answer"), body.get().len()),
            Outbound::Publish { service, signal, param, body, .. } => {
                let size = body.get().len() + param.as_ref().map_or(0, |param| param.get().len());
                queue.room(format_args!("{service} {signal}"), size)
            }
            Outbound::Put { surface, content } => queue.room(format_args!("{} {}", surface.point.name(), surface.id), content.get().len()),
            Outbound::State { body } => queue.room(format_args!("the state of the plugin"), body.get().len()),
            _ => Ok(()),
        };
        match (fits, message) {
            (Ok(()), message) => queue.out.push(message),
            (Err(failure), Outbound::Done { id, .. } | Outbound::Part { id, .. }) => queue.out.push(Outbound::Failed { id, failure }),
            (Err(_), _) => {}
        }
    }
}

pub(crate) fn text_of(body: Vec<u8>) -> Box<RawValue> {
    String::from_utf8(body)
        .ok()
        .and_then(|text| RawValue::from_string(text).ok())
        .unwrap_or_else(|| RawValue::NULL.to_owned())
}

pub(crate) fn bytes_of(body: Box<RawValue>) -> Vec<u8> {
    Box::<str>::from(body).into_string().into_bytes()
}

/// 调别人服务的那一头。
pub(crate) struct HostWire {
    pub link: Link,
    pub service: &'static str,
    pub within: &'static [(&'static str, u32)],
}

impl Wire for HostWire {
    fn call<'a>(&'a self, _caller: Caller, method: &'a str, body: Vec<u8>, parts: Parts) -> BoxFuture<'a, Result<Vec<u8>, Failure>> {
        let id = {
            let during = self.link.origin.get();
            let mut queue = self.link.lock();
            let id = queue.id();
            match queue.room(format_args!("{} {method}", self.service), body.len()) {
                Ok(()) => {
                    if self.service == "timer/v1" && method == "now" {
                        queue.clocks.insert(id, ());
                    }
                    queue.listeners.insert(id, (during, parts));
                    queue.out.push(Outbound::Call {
                        id,
                        service: self.service.to_owned(),
                        method: method.to_owned(),
                        body: text_of(body),
                        budget_ms: method_budget_ms(self.within, method).unwrap_or(BUDGET_MS),
                        during,
                    });
                }
                Err(failure) => drop(queue.answers.insert(id, Err(failure))),
            }
            id
        };
        Box::pin(Pending { link: self.link.clone(), id, done: false })
    }
}

struct Pending {
    link: Link,
    id: u64,
    done: bool,
}

impl Future for Pending {
    type Output = Result<Vec<u8>, Failure>;

    fn poll(mut self: Pin<&mut Self>, _context: &mut Context<'_>) -> Poll<Self::Output> {
        let answer = self.link.lock().answers.remove(&self.id);
        match answer {
            Some(answer) => {
                self.done = true;
                Poll::Ready(answer)
            }
            None => Poll::Pending,
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        let listener = {
            let mut queue = self.link.lock();
            if !self.done && queue.answers.remove(&self.id).is_none() {
                queue.out.push(Outbound::Cancel { id: self.id });
            }
            queue.clocks.remove(&self.id);
            queue.listeners.remove(&self.id)
        };
        drop(listener);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_carries_the_time_its_contract_gives_it() {
        let link = Link::default();
        let wire = HostWire { link: link.clone(), service: "slow/v1", within: &[("think", 120)] };
        for method in ["think", "nod"] {
            let _pending = wire.call(Caller::default(), method, b"null".to_vec(), Parts::default());
        }
        let budgets: Vec<u32> = link
            .lock()
            .out
            .iter()
            .filter_map(|message| match message {
                Outbound::Call { budget_ms, .. } => Some(*budget_ms),
                _ => None,
            })
            .collect();
        assert_eq!(budgets, [120_000, 30_000]);
    }

    fn long(size: usize) -> Vec<u8> {
        format!("\"{}\"", "x".repeat(size - 2)).into_bytes()
    }

    #[test]
    fn what_is_too_large_for_one_message_is_held_back_and_its_caller_told() {
        let link = Link::default();
        for size in [LARGEST, LARGEST + 1] {
            link.push(Outbound::Done { id: size as u64, body: text_of(long(size)) });
            link.push(Outbound::Part { id: size as u64, body: text_of(long(size)) });
            link.push(Outbound::State { body: text_of(long(size)) });
            assert_eq!(link.lock().out.len(), 3 - usize::from(size > LARGEST));
            let failed = |message: &Outbound| matches!(message, Outbound::Failed { failure, .. } if failure.is(Failure::TOO_LARGE));
            assert_eq!(link.lock().take().iter().filter(|message| failed(message)).count(), if size > LARGEST { 2 } else { 0 });
        }
    }

    #[test]
    fn a_call_that_is_too_large_fails_at_once_and_never_leaves() {
        let link = Link::default();
        let wire = HostWire { link: link.clone(), service: "slow/v1", within: &[] };
        let mut calls: Vec<_> = (0..5).map(|_| wire.call(Caller::default(), "think", long(LARGEST), Parts::default())).collect();
        let mut context = Context::from_waker(std::task::Waker::noop());
        let mut refused = |call: &mut BoxFuture<'_, Result<Vec<u8>, Failure>>| match call.as_mut().poll(&mut context) {
            Poll::Ready(Err(failure)) => failure.is(Failure::TOO_LARGE),
            _ => false,
        };
        assert_eq!(calls.iter_mut().map(&mut refused).collect::<Vec<_>>(), [false, false, false, true, true]);
        assert_eq!(link.lock().take().len(), 3);
        assert!(refused(&mut wire.call(Caller::default(), "think", long(LARGEST + 1), Parts::default())));
        assert!(!refused(&mut wire.call(Caller::default(), "think", long(LARGEST), Parts::default())));
    }
}
