use std::{
    collections::HashMap,
    future::{self, Future},
    pin::Pin,
    sync::{Arc, Mutex, MutexGuard, PoisonError},
    task::{Context, Poll, Waker},
};

use fuyu_system_base::{BoxFuture, Failure, Out, Parts};
use serde::Serialize;
use serde_json::Value;

use crate::{Result, subscription::Subscription};

pub type Flow = BoxFuture<'static, std::result::Result<(), Failure>>;

pub fn hold(start: impl FnOnce() -> Result<Subscription> + Send + 'static) -> Flow {
    Box::pin(async move {
        let _held = start().map_err(Failure::from)?;
        future::pending::<()>().await;
        Ok(())
    })
}

pub struct Latest<T> {
    out: Out<T>,
    last: Mutex<Option<T>>,
}

impl<T: Serialize + PartialEq> Latest<T> {
    pub fn new(out: Out<T>) -> Arc<Self> {
        Arc::new(Self {
            out,
            last: Mutex::new(None),
        })
    }

    pub fn publish(&self, value: T) {
        self.publish_with(|| Some(value));
    }

    pub fn publish_with(&self, read: impl FnOnce() -> Option<T>) {
        let mut last = lock(&self.last);
        let Some(value) = read() else {
            return;
        };
        if last.as_ref() != Some(&value) && self.out.send(&value).is_ok() {
            *last = Some(value);
        }
    }
}

struct Sinks<T> {
    next: u64,
    by_plugin: HashMap<String, (u64, Arc<Out<T>>)>,
}

pub struct PerPlugin<T>(Arc<Mutex<Sinks<T>>>);

impl<T> Clone for PerPlugin<T> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<T> Default for PerPlugin<T> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(Sinks {
            next: 0,
            by_plugin: HashMap::new(),
        })))
    }
}

impl<T: Serialize + 'static> PerPlugin<T> {
    pub fn listen(&self, plugin: &str, out: Out<T>) -> Flow {
        let sinks = self.clone();
        let plugin = plugin.to_owned();
        hold(move || {
            let id = {
                let mut all = lock(&sinks.0);
                all.next += 1;
                let id = all.next;
                all.by_plugin.insert(plugin.clone(), (id, Arc::new(out)));
                id
            };
            Ok(Subscription::new(move || {
                let mut all = lock(&sinks.0);
                if all.by_plugin.get(&plugin).is_some_and(|sink| sink.0 == id) {
                    all.by_plugin.remove(&plugin);
                }
            }))
        })
    }

    pub fn send(&self, plugin: &str, value: &T) -> bool {
        let sink = lock(&self.0)
            .by_plugin
            .get(plugin)
            .map(|sink| Arc::clone(&sink.1));
        sink.is_some_and(|out| out.send(value).is_ok())
    }
}

#[derive(Clone, Default)]
pub struct Heard(Arc<Mutex<Vec<Value>>>);

impl Heard {
    pub fn out<T: Serialize>(&self) -> Out<T> {
        let heard = self.clone();
        Out::new(Parts::new(Arc::new(move |body: Vec<u8>| {
            if let Ok(value) = serde_json::from_slice(&body) {
                lock(&heard.0).push(value);
            }
        })))
    }

    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *lock(&self.0))
    }
}

pub fn begin(flow: &mut Flow) -> Poll<std::result::Result<(), Failure>> {
    let mut context = Context::from_waker(Waker::noop());
    Pin::new(flow).as_mut().poll(&mut context)
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Code, Error};
    use serde_json::json;

    #[test]
    fn what_was_started_lives_as_long_as_the_flow() {
        let held = Arc::new(());
        let theirs = Arc::clone(&held);
        let mut flow = hold(move || Ok(Subscription::new(move || drop(theirs))));
        assert!(begin(&mut flow).is_pending());
        assert_eq!(Arc::strong_count(&held), 2);
        drop(flow);
        assert_eq!(Arc::strong_count(&held), 1);
        let mut failed = hold(|| Err(Error::unsupported("no")));
        let Poll::Ready(Err(failure)) = begin(&mut failed) else {
            panic!("not answered");
        };
        assert_eq!(failure.code, Code::Unsupported.as_str());
    }

    #[test]
    fn a_value_is_passed_on_only_when_it_changes() {
        let heard = Heard::default();
        let latest = Latest::new(heard.out::<u8>());
        for value in [1, 1, 2, 2, 1] {
            latest.publish(value);
        }
        latest.publish_with(|| None);
        assert_eq!(heard.take(), [json!(1), json!(2), json!(1)]);
    }

    #[test]
    fn each_plugin_hears_only_what_is_sent_to_it() {
        let sinks = PerPlugin::<u8>::default();
        assert!(!sinks.send("a", &1));
        let (first, second) = (Heard::default(), Heard::default());
        let mut old = sinks.listen("a", first.out());
        assert!(begin(&mut old).is_pending());
        let mut new = sinks.listen("a", second.out());
        assert!(begin(&mut new).is_pending());
        drop(old);
        assert!(sinks.send("a", &2));
        assert!(!sinks.send("b", &3));
        assert_eq!((first.take(), second.take()), (vec![], vec![json!(2)]));
        drop(new);
        assert!(!sinks.send("a", &4));
    }
}
