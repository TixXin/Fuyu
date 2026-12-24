use std::{
    collections::BTreeMap,
    future::Future,
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll},
};

use fuyu_api::{BoxFuture, Caller, Failure, Outbound, Parts, Wire};
use serde_json::value::RawValue;

const BUDGET_MS: u32 = 30_000;

#[derive(Default)]
pub(crate) struct Queue {
    pub next: u64,
    pub out: Vec<Outbound>,
    pub listeners: BTreeMap<u64, Parts>,
    pub answers: BTreeMap<u64, Result<Vec<u8>, Failure>>,
    pub during: Option<u64>,
}

impl Queue {
    pub fn id(&mut self) -> u64 {
        self.next += 1;
        self.next
    }
}

#[derive(Clone, Default)]
pub(crate) struct Link(Arc<Mutex<Queue>>);

impl Link {
    pub fn lock(&self) -> MutexGuard<'_, Queue> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn push(&self, message: Outbound) {
        self.lock().out.push(message);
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

impl HostWire {
    fn budget_ms(&self, method: &str) -> u32 {
        let own = self.within.iter().find(|(name, _)| *name == method);
        own.map_or(BUDGET_MS, |(_, secs)| secs.saturating_mul(1_000))
    }
}

impl Wire for HostWire {
    fn call<'a>(&'a self, _caller: Caller, method: &'a str, body: Vec<u8>, parts: Parts) -> BoxFuture<'a, Result<Vec<u8>, Failure>> {
        let id = {
            let mut queue = self.link.lock();
            let id = queue.id();
            let during = queue.during;
            queue.listeners.insert(id, parts);
            queue.out.push(Outbound::Call {
                id,
                service: self.service.to_owned(),
                method: method.to_owned(),
                body: text_of(body),
                budget_ms: self.budget_ms(method),
                during,
            });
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
}
