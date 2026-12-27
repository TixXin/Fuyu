use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use fuyu_system_base::Out;
use serde::{Serialize, de::DeserializeOwned};
use serde_json::Value;

use crate::{
    flow::{Flow, hold},
    subscription::Subscription,
};

type Confirmation = Arc<dyn Fn() + Send + Sync>;

pub trait Events: Send + Sync {
    fn emit(&self, owner: &str, service: &str, event: &str, body: Value) -> bool;

    fn emit_confirmed(
        &self,
        owner: &str,
        service: &str,
        event: &str,
        body: Value,
        done: Confirmation,
    ) -> bool {
        let sent = self.emit(owner, service, event, body);
        if sent {
            done();
        }
        sent
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Emitted {
    pub owner: String,
    pub service: String,
    pub event: String,
    pub body: Value,
}

#[derive(Default)]
pub struct Recorder {
    seen: Mutex<Vec<Emitted>>,
    refuse: Mutex<bool>,
}

impl Recorder {
    pub fn take(&self) -> Vec<Emitted> {
        std::mem::take(&mut *lock(&self.seen))
    }

    pub fn refuse(&self, refuse: bool) {
        *lock(&self.refuse) = refuse;
    }
}

impl Events for Recorder {
    fn emit(&self, owner: &str, service: &str, event: &str, body: Value) -> bool {
        if *lock(&self.refuse) {
            return false;
        }
        lock(&self.seen).push(Emitted {
            owner: owner.to_owned(),
            service: service.to_owned(),
            event: event.to_owned(),
            body,
        });
        true
    }
}

type Sink = Arc<dyn Fn(Value, Option<Confirmation>) -> bool + Send + Sync>;

#[derive(Default)]
struct Open {
    next: u64,
    sinks: HashMap<(String, String, String), (u64, Sink)>,
}

#[derive(Clone, Default)]
pub struct Streams(Arc<Mutex<Open>>);

impl Streams {
    pub fn listen<T>(
        &self,
        owner: &str,
        service: &str,
        event: &str,
        out: Out<T>,
        ready: impl FnOnce() + Send + 'static,
    ) -> Flow
    where
        T: Serialize + DeserializeOwned + Send + 'static,
    {
        let streams = self.clone();
        let key = (owner.to_owned(), service.to_owned(), event.to_owned());
        hold(move || {
            let sink: Sink = Arc::new(move |body, done| {
                serde_json::from_value::<T>(body).is_ok_and(|body| match done {
                    Some(done) => out.send_confirmed(&body, done).is_ok(),
                    None => out.send(&body).is_ok(),
                })
            });
            let id = {
                let mut open = lock(&streams.0);
                open.next += 1;
                let id = open.next;
                open.sinks.insert(key.clone(), (id, sink));
                id
            };
            ready();
            Ok(Subscription::new(move || {
                let mut open = lock(&streams.0);
                if open.sinks.get(&key).is_some_and(|held| held.0 == id) {
                    open.sinks.remove(&key);
                }
            }))
        })
    }

    fn sink(&self, owner: &str, service: &str, event: &str) -> Option<Sink> {
        let key = (owner.to_owned(), service.to_owned(), event.to_owned());
        lock(&self.0)
            .sinks
            .get(&key)
            .map(|held| Arc::clone(&held.1))
    }
}

impl Events for Streams {
    fn emit(&self, owner: &str, service: &str, event: &str, body: Value) -> bool {
        self.sink(owner, service, event).is_some_and(|sink| sink(body, None))
    }

    fn emit_confirmed(
        &self,
        owner: &str,
        service: &str,
        event: &str,
        body: Value,
        done: Confirmation,
    ) -> bool {
        self.sink(owner, service, event).is_some_and(|sink| sink(body, Some(done)))
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
