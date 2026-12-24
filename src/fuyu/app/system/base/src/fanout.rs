use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use serde_json::Value;

use crate::{Result, events::Events, subscription::Subscription};

#[derive(Default)]
struct State {
    owners: BTreeMap<u64, String>,
    source: Option<Subscription>,
    next: u64,
}

struct Shared {
    service: &'static str,
    events: Arc<dyn Events>,
    state: Mutex<State>,
    starting: Mutex<()>,
    last: Mutex<BTreeMap<String, Value>>,
}

#[derive(Clone)]
pub struct Fanout {
    shared: Arc<Shared>,
}

#[derive(Clone)]
pub struct Outlet {
    shared: Arc<Shared>,
}

impl Outlet {
    pub fn send(&self, event: &str, body: Value) {
        let owners: Vec<String> = lock(&self.shared.state).owners.values().cloned().collect();
        for owner in owners {
            self.shared
                .events
                .emit(&owner, self.shared.service, event, body.clone());
        }
    }

    pub fn publish(&self, state: &str, body: Value) {
        let mut last = lock(&self.shared.last);
        if last.get(state) != Some(&body) {
            last.insert(state.to_owned(), body.clone());
            self.send(state, body);
        }
    }
}

impl Fanout {
    pub fn new(service: &'static str, events: Arc<dyn Events>) -> Self {
        Self {
            shared: Arc::new(Shared {
                service,
                events,
                state: Mutex::new(State::default()),
                starting: Mutex::new(()),
                last: Mutex::new(BTreeMap::new()),
            }),
        }
    }

    pub fn subscribe(
        &self,
        owner: &str,
        start: impl FnOnce(Outlet) -> Result<Subscription>,
    ) -> Result<Subscription> {
        let starting = lock(&self.shared.starting);
        let (id, running) = {
            let mut state = lock(&self.shared.state);
            state.next += 1;
            let id = state.next;
            state.owners.insert(id, owner.to_owned());
            (id, state.source.is_some())
        };
        if !running {
            let outlet = Outlet {
                shared: Arc::clone(&self.shared),
            };
            match start(outlet) {
                Ok(source) => lock(&self.shared.state).source = Some(source),
                Err(error) => {
                    lock(&self.shared.state).owners.remove(&id);
                    return Err(error);
                }
            }
        }
        drop(starting);
        let shared = Arc::clone(&self.shared);
        Ok(Subscription::new(move || {
            let _starting = lock(&shared.starting);
            let source = {
                let mut state = lock(&shared.state);
                state.owners.remove(&id);
                if state.owners.is_empty() {
                    state.source.take()
                } else {
                    None
                }
            };
            let stopped = source.is_some();
            drop(source);
            if stopped {
                lock(&shared.last).clear();
            }
        }))
    }

    pub fn subscribe_state(
        &self,
        owner: &str,
        state: &str,
        current: impl FnOnce() -> Option<Value>,
        start: impl FnOnce(Outlet) -> Result<Subscription>,
    ) -> Result<Subscription> {
        let subscription = self.subscribe(owner, start)?;
        let mut last = lock(&self.shared.last);
        if let Some(body) = last.get(state).cloned().or_else(current) {
            last.insert(state.to_owned(), body.clone());
            self.shared
                .events
                .emit(owner, self.shared.service, state, body);
        }
        drop(last);
        Ok(subscription)
    }

    pub fn is_running(&self) -> bool {
        lock(&self.shared.state).source.is_some()
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Error, events::Recorder};
    use serde_json::json;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn source(stops: &Arc<AtomicUsize>) -> Subscription {
        let stops = Arc::clone(stops);
        Subscription::new(move || {
            stops.fetch_add(1, Ordering::SeqCst);
        })
    }

    #[test]
    fn one_source_serves_everyone_and_stops_with_the_last_subscriber() {
        let recorder = Arc::new(Recorder::default());
        let events: Arc<dyn Events> = recorder.clone();
        let fanout = Fanout::new("x/v1", events);
        let (starts, stops) = (Arc::new(AtomicUsize::new(0)), Arc::new(AtomicUsize::new(0)));
        let outlet = Arc::new(Mutex::new(None));
        let subscribe = |owner: &str| {
            fanout
                .subscribe(owner, |made| {
                    starts.fetch_add(1, Ordering::SeqCst);
                    *lock(&outlet) = Some(made);
                    Ok(source(&stops))
                })
                .unwrap()
        };
        let first = subscribe("a");
        let second = subscribe("b");
        assert_eq!(starts.load(Ordering::SeqCst), 1);
        lock(&outlet).as_ref().unwrap().send("changed", json!(1));
        let owners: Vec<String> = recorder.take().into_iter().map(|seen| seen.owner).collect();
        assert_eq!(owners, ["a", "b"]);
        drop(first);
        assert!(fanout.is_running());
        drop(second);
        assert!(!fanout.is_running());
        assert_eq!(stops.load(Ordering::SeqCst), 1);
        let third = subscribe("c");
        assert_eq!(starts.load(Ordering::SeqCst), 2);
        drop(third);
    }

    #[test]
    fn a_state_starts_with_the_whole_value_and_then_sends_changes_only() {
        let recorder = Arc::new(Recorder::default());
        let events: Arc<dyn Events> = recorder.clone();
        let fanout = Fanout::new("x/v1", events);
        let outlet = Arc::new(Mutex::new(None));
        let subscribe = |owner: &str, now: i64| {
            fanout
                .subscribe_state(owner, "level", || Some(json!(now)), |made| {
                    *lock(&outlet) = Some(made);
                    Ok(Subscription::new(|| {}))
                })
                .unwrap()
        };
        let seen = || -> Vec<(String, Value)> {
            let all = recorder.take().into_iter();
            all.map(|seen| (seen.owner, seen.body)).collect()
        };
        let first = subscribe("a", 1);
        assert_eq!(seen(), [("a".to_owned(), json!(1))]);
        let publish = |value: i64| lock(&outlet).as_ref().unwrap().publish("level", json!(value));
        publish(1);
        assert!(seen().is_empty());
        publish(2);
        assert_eq!(seen(), [("a".to_owned(), json!(2))]);
        let second = subscribe("b", 9);
        assert_eq!(seen(), [("b".to_owned(), json!(2))]);
        drop((first, second));
        let third = subscribe("c", 9);
        assert_eq!(seen(), [("c".to_owned(), json!(9))]);
        drop(third);
    }

    #[test]
    fn a_source_that_cannot_start_leaves_nothing_behind() {
        let events: Arc<dyn Events> = Arc::new(Recorder::default());
        let fanout = Fanout::new("x/v1", events);
        let failed = fanout.subscribe("a", |_| Err(Error::unsupported("no hardware")));
        assert_eq!(failed.err().map(|error| error.code), Some(Code::Unsupported));
        assert!(!fanout.is_running());
    }
}
