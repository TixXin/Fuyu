use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex},
};

use fuyu_api::{Confirmation, Failure, SignalKind};
use serde_json::value::RawValue;
use tokio::{task::AbortHandle, time::Instant};

use crate::{limits::Limits, lock, shared::SYSTEM};

const NAME_LIMIT: usize = 64;
const SIGNAL_LIMIT: usize = fuyu_api::MESSAGE_LIMIT - 128;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct Key {
    pub service: Arc<str>,
    pub signal: Arc<str>,
    pub param: Arc<str>,
    pub owner: Option<Arc<str>>,
}

#[derive(Clone)]
pub(crate) struct Item {
    pub seq: u64,
    confirm: Option<Confirmation>,
    pub path: Vec<Arc<str>>,
    pub body: Arc<RawValue>,
    pub by_user: Option<Instant>,
}

pub(crate) struct Delivery {
    pub receipt: Receipt,
    pub content: Content,
}

pub(crate) enum Content {
    Signal(Item),
    Gap { from: u64 },
    Failed { failure: Failure, retrying: bool },
}

pub(crate) struct Receipt {
    pub key: Key,
    pub watch: u64,
    pub seq: u64,
    pub retry: bool,
    stamp: u64,
    event: bool,
    failure: Option<(u64, bool)>,
    confirm: Option<Confirmation>,
}

struct Watch {
    id: u64,
    run: Option<u64>,
    stamp: u64,
    got: u64,
    warned: bool,
}

#[derive(Default)]
struct Sub {
    watches: Vec<Watch>,
    retry_through: u64,
    skipped: u64,
}

struct Source {
    generation: u64,
    task: AbortHandle,
    ended: Option<Interruption>,
}

struct Interruption {
    failure: Failure,
    retrying: bool,
    through: u64,
}

type Hears = Arc<dyn Fn(&RawValue) + Send + Sync>;

struct Topic {
    kind: SignalKind,
    seq: u64,
    events: VecDeque<(Instant, Item)>,
    bytes: usize,
    last: HashMap<Arc<str>, Item>,
    subs: HashMap<Arc<str>, Sub>,
    listeners: HashMap<u64, Hears>,
    source: Option<Source>,
    provider: Option<Arc<str>>,
}

impl Drop for Topic {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.task.abort();
        }
    }
}

impl Topic {
    fn new(kind: SignalKind) -> Self {
        Self {
            kind,
            seq: 0,
            events: VecDeque::new(),
            bytes: 0,
            last: HashMap::new(),
            subs: HashMap::new(),
            listeners: HashMap::new(),
            source: None,
            provider: None,
        }
    }

    fn unused(&self) -> bool {
        self.subs.is_empty() && self.listeners.is_empty()
    }

    fn done(&self) -> bool {
        self.unused() && (self.source.is_some() || self.last.is_empty())
    }

    fn accepts(&self, generation: u64) -> bool {
        self.source.as_ref().is_some_and(|source| {
            source.generation == generation && source.ended.is_none()
        })
    }

    fn needs_source(&self) -> bool {
        self.source.as_ref().is_none_or(|source| {
            source.ended.as_ref().is_some_and(|issue| !issue.retrying)
        })
    }

    fn trim(&mut self, limits: &Limits) {
        let watches = self.subs.values().flat_map(|sub| &sub.watches);
        let read = watches.map(|watch| watch.got).min().unwrap_or(u64::MAX);
        while self.events.front().is_some_and(|(at, item)| {
            item.seq <= read
                || at.elapsed() > limits.events_for
                || self.events.len() > limits.events
                || self.bytes > limits.event_bytes
        }) {
            if let Some((_, item)) = self.events.pop_front() {
                self.bytes -= item.body.get().len();
            }
        }
    }
}

#[derive(Default)]
struct Left {
    states: usize,
    bytes: usize,
    memory: usize,
    refused: bool,
}

#[derive(Default)]
struct Tables {
    topics: HashMap<Key, Topic>,
    left: HashMap<Arc<str>, Left>,
    next: u64,
}

fn dropped(left: &mut HashMap<Arc<str>, Left>, topic: &Topic) {
    for (provider, item) in &topic.last {
        if let Some(of) = left.get_mut(provider) {
            of.states = of.states.saturating_sub(1);
            of.bytes = of.bytes.saturating_sub(item.body.get().len());
        }
    }
}

impl Tables {
    fn remove(&mut self, key: &Key) -> Option<Topic> {
        let topic = self.topics.remove(key)?;
        dropped(&mut self.left, &topic);
        Some(topic)
    }

    fn refusal(&self, key: &Key, publish: &Publish, limits: &Limits) -> Option<String> {
        let (service, signal, size) = (&key.service, &key.signal, publish.body.get().len());
        if signal.len() > NAME_LIMIT {
            return Some(format!(
                "a signal of {service} was not taken: its name is {} bytes, and it can have {NAME_LIMIT} bytes",
                signal.len()
            ));
        }
        if publish.kind != SignalKind::State {
            return None;
        }
        let now = self.left.get(publish.provider);
        let (states, bytes) = now.map_or((0, 0), |now| (now.states, now.bytes + now.memory));
        let topic = self.topics.get(key);
        let old = topic.and_then(|topic| topic.last.get(publish.provider));
        let after = bytes - old.map_or(0, |old| old.body.get().len()) + size;
        if after > limits.state_bytes {
            Some(format!(
                "{service} {signal} was not taken: it is {size} bytes, all its states together would be {after}, and the limit is {}; the one before is kept",
                limits.state_bytes
            ))
        } else if old.is_none() && states >= limits.states {
            Some(format!(
                "{service} {signal} was not taken: a plugin can have at most {} states",
                limits.states
            ))
        } else {
            None
        }
    }

    fn count(&mut self, provider: &Arc<str>, old: Option<usize>, new: usize) {
        let left = self.left.entry(Arc::clone(provider)).or_default();
        left.states += usize::from(old.is_none());
        left.bytes = left.bytes - old.unwrap_or(0) + new;
    }
}

pub(crate) struct Hub {
    tables: Mutex<Tables>,
    limits: Limits,
}

pub(crate) struct Publish<'a> {
    pub provider: &'a Arc<str>,
    pub source: Option<u64>,
    pub confirm: Option<Confirmation>,
    pub active: bool,
    pub kind: SignalKind,
    pub path: Vec<Arc<str>>,
    pub body: Arc<RawValue>,
    pub by_user: bool,
}

impl Hub {
    pub fn new(limits: Limits) -> Self {
        Self {
            tables: Mutex::default(),
            limits,
        }
    }

    pub fn watch(&self, plugin: &Arc<str>, run: u64, id: u64, key: &Key, kind: SignalKind) -> bool {
        let mut tables = lock(&self.tables);
        tables.next += 1;
        let stamp = tables.next;
        let topic = tables
            .topics
            .entry(key.clone())
            .or_insert_with(|| Topic::new(kind));
        let first = topic.needs_source();
        let sub = topic.subs.entry(Arc::clone(plugin)).or_default();
        let parked = sub.watches.iter().position(|w| w.run.is_none() && w.id == id)
            .or_else(|| sub.watches.iter().position(|w| w.run.is_none()));
        let mut watch = Watch {
            id,
            run: Some(run),
            stamp,
            got: if topic.kind == SignalKind::State { 0 } else { topic.seq },
            warned: false,
        };
        if let Some(index) = parked {
            if topic.kind == SignalKind::Event {
                watch.got = sub.watches[index].got;
            }
            sub.watches[index] = watch;
        } else {
            sub.watches.push(watch);
        }
        first
    }

    pub fn listen(
        &self,
        key: &Key,
        kind: SignalKind,
        provider: Option<&str>,
        hears: Hears,
    ) -> (u64, bool) {
        let mut tables = lock(&self.tables);
        tables.next += 1;
        let number = tables.next;
        let topic = tables
            .topics
            .entry(key.clone())
            .or_insert_with(|| Topic::new(kind));
        let first = topic.needs_source();
        topic.listeners.insert(number, Arc::clone(&hears));
        let now = provider
            .and_then(|now| topic.last.get(now))
            .map(|item| Arc::clone(&item.body));
        drop(tables);
        if let Some(body) = now {
            hears(&body);
        }
        (number, first)
    }

    pub fn stop_listening(&self, key: &Key, number: u64) {
        let mut tables = lock(&self.tables);
        if let Some(topic) = tables.topics.get_mut(key) {
            topic.listeners.remove(&number);
            if topic.done() {
                tables.remove(key);
            }
        }
    }

    pub fn start_source(&self, key: &Key, spawn: impl FnOnce(u64) -> AbortHandle) {
        let mut tables = lock(&self.tables);
        tables.next += 1;
        let generation = tables.next;
        if let Some(topic) = tables.topics.get_mut(key)
            && topic.needs_source() && !topic.unused()
        {
            topic.source = Some(Source { generation, task: spawn(generation), ended: None });
        }
    }

    pub fn source_ended(
        &self,
        key: &Key,
        generation: u64,
        failure: Failure,
        retrying: bool,
    ) -> Option<Vec<Arc<str>>> {
        let mut tables = lock(&self.tables);
        let through = tables.next;
        let topic = tables.topics.get_mut(key).filter(|t| t.accepts(generation))?;
        let failure = if failure.code.len() + failure.message.len() > SIGNAL_LIMIT / 6 {
            Failure::new(Failure::TOO_LARGE, "the subscription error was too large")
        } else {
            failure
        };
        topic.source.as_mut()?.ended = Some(Interruption { failure, retrying, through });
        Some(topic.subs.keys().cloned().collect())
    }

    pub fn reconnect(&self, key: &Key, previous: u64) -> Option<u64> {
        let mut tables = lock(&self.tables);
        tables.next += 1;
        let generation = tables.next;
        let source = tables.topics.get_mut(key)?.source.as_mut()?;
        if source.generation != previous || !source.ended.as_ref()?.retrying {
            return None;
        }
        source.generation = generation;
        source.ended = None;
        Some(generation)
    }

    pub fn unwatch(&self, plugin: &str, watch: u64, key: &Key) {
        let mut tables = lock(&self.tables);
        let Some(topic) = tables.topics.get_mut(key) else {
            return;
        };
        if let Some(sub) = topic.subs.get_mut(plugin) {
            sub.watches.retain(|known| known.run.is_none() || known.id != watch);
            if sub.watches.is_empty() {
                topic.subs.remove(plugin);
            }
        }
        topic.trim(&self.limits);
        if topic.done() {
            tables.remove(key);
        }
    }

    pub fn publish(&self, key: &Key, publish: Publish) -> Result<Vec<Arc<str>>, Option<String>> {
        if publish.kind == SignalKind::Unknown {
            return Ok(Vec::new());
        }
        let mut tables = lock(&self.tables);
        let by_plugin = &**publish.provider != SYSTEM;
        if let Some(generation) = publish.source
            && !tables.topics.get(key).is_some_and(|topic| topic.accepts(generation))
        {
            return Ok(Vec::new());
        }
        if publish.kind == SignalKind::Event && !publish.active {
            return Ok(Vec::new());
        }
        if publish.kind == SignalKind::State && publish.body.get().len() > SIGNAL_LIMIT {
            return Err(Some(format!("{} {} state was too large to deliver", key.service, key.signal)));
        }
        if by_plugin {
            let refusal = tables.refusal(key, &publish, &self.limits);
            let left = tables.left.entry(Arc::clone(publish.provider)).or_default();
            let told = std::mem::replace(&mut left.refused, refusal.is_some());
            if refusal.is_some() {
                return Err(refusal.filter(|_| !told));
            }
        }
        let known = publish.kind == SignalKind::State || tables.topics.contains_key(key);
        if !known {
            return Ok(Vec::new());
        }
        let topic = tables
            .topics
            .entry(key.clone())
            .or_insert_with(|| Topic::new(publish.kind));
        if topic.kind != publish.kind && topic.seq != 0 {
            return Err(Some(format!("{} {} changed signal kind", key.service, key.signal)));
        }
        topic.kind = publish.kind;
        if publish.source.is_some() {
            for watch in topic.subs.values_mut().flat_map(|sub| &mut sub.watches) {
                watch.warned = false;
            }
        }
        let starts =
            publish.kind == SignalKind::State && !topic.last.contains_key(publish.provider);
        topic.seq += 1;
        let item = Item {
            seq: topic.seq,
            confirm: publish.confirm,
            path: publish.path,
            body: publish.body,
            by_user: (publish.by_user && !starts).then(Instant::now),
        };
        let mut counted = None;
        match publish.kind {
            SignalKind::State => {
                let before = topic
                    .last
                    .insert(Arc::clone(publish.provider), item.clone());
                counted = by_plugin.then(|| before.map(|before| before.body.get().len()));
            }
            SignalKind::Event => {
                topic.bytes += item.body.get().len();
                topic.events.push_back((Instant::now(), item.clone()));
                topic.trim(&self.limits);
            }
            _ => return Ok(Vec::new()),
        }
        let (mut listeners, mut plugins) = (Vec::<Hears>::new(), Vec::new());
        if publish.active {
            topic.provider = Some(Arc::clone(publish.provider));
            listeners.extend(topic.listeners.values().cloned());
            plugins.extend(topic.subs.keys().cloned());
        }
        if let Some(before) = counted {
            tables.count(publish.provider, before, item.body.get().len());
        }
        drop(tables);
        for hears in listeners {
            hears(&item.body);
        }
        Ok(plugins)
    }

    pub fn provider_changed(
        &self,
        serves: &dyn Fn(&str) -> bool,
        now: Option<&str>,
    ) -> Vec<Arc<str>> {
        let mut nudged = BTreeSet::new();
        let mut heard = Vec::new();
        for (key, topic) in &mut lock(&self.tables).topics {
            if !serves(&key.service)
                || topic.kind != SignalKind::State
                || topic.provider.as_deref() == now
            {
                continue;
            }
            topic.provider = now.map(Arc::from);
            topic.seq += 1;
            let seq = topic.seq;
            if let Some(item) = now.and_then(|now| topic.last.get_mut(now)) {
                item.seq = seq;
                nudged.extend(topic.subs.keys().cloned());
                heard.extend(
                    topic
                        .listeners
                        .values()
                        .map(|hears| (Arc::clone(hears), Arc::clone(&item.body))),
                );
            }
        }
        for (hears, body) in heard {
            hears(&body);
        }
        nudged.into_iter().collect()
    }

    pub fn collect(
        &self,
        plugin: &str,
        run: u64,
        provider: &dyn Fn(&str) -> Option<Arc<str>>,
        most: usize,
        room: usize,
    ) -> (Vec<Delivery>, bool) {
        let mut found = Vec::new();
        let mut size = 0;
        let mut more = false;
        for (key, topic) in &mut lock(&self.tables).topics {
            topic.trim(&self.limits);
            let Some(sub) = topic.subs.get(plugin) else {
                continue;
            };
            let watches = || sub.watches.iter().filter(|w| w.run == Some(run));
            let mut push = |watch: &Watch, seq: u64, content: Content| {
                let (bytes, event, failure) = match &content {
                    Content::Signal(item) => (item.body.get().len(), topic.kind == SignalKind::Event, None),
                    Content::Gap { .. } => (0, false, None),
                    Content::Failed { failure, retrying } => (
                        failure.message.len() + failure.code.len(),
                        false,
                        topic.source.as_ref().map(|source| (source.generation, *retrying)),
                    ),
                };
                let retry = event && seq <= sub.retry_through;
                if !found.is_empty() && (retry || found.len() >= most || size + bytes > room) {
                    return false;
                }
                size += bytes;
                let receipt = Receipt {
                    key: key.clone(),
                    watch: watch.id,
                    stamp: watch.stamp,
                    seq,
                    event,
                    retry,
                    failure,
                    confirm: match &content {
                        Content::Signal(item) => item.confirm.clone(),
                        _ => None,
                    },
                };
                found.push(Delivery { receipt, content });
                !retry
            };
            if topic.kind == SignalKind::State {
                if let Some(item) = provider(&key.service).and_then(|now| topic.last.get(&now)) {
                    for watch in watches().filter(|w| w.got < item.seq) {
                        if !push(watch, item.seq, Content::Signal(item.clone())) {
                            return (found, true);
                        }
                    }
                }
            } else {
                let floor = topic.events.front().map_or(topic.seq, |(_, item)| item.seq - 1);
                for watch in watches().filter(|w| w.got < floor) {
                    if !push(watch, floor, Content::Gap { from: watch.got + 1 }) {
                        return (found, true);
                    }
                    more |= floor < topic.seq;
                }
                let earliest = watches().filter(|w| w.got >= floor).map(|w| w.got).min();
                let skip = earliest.unwrap_or(topic.seq) - floor;
                for (_, item) in topic.events.iter().skip(skip as usize) {
                    for watch in watches().filter(|w| w.got >= floor && w.got < item.seq) {
                        let content = if item.seq == sub.skipped || item.body.get().len() > SIGNAL_LIMIT {
                            Content::Gap { from: item.seq }
                        } else {
                            Content::Signal(item.clone())
                        };
                        if !push(watch, item.seq, content) {
                            return (found, true);
                        }
                    }
                }
            }
            if let Some(ended) = topic.source.as_ref().and_then(|s| s.ended.as_ref()) {
                for watch in watches().filter(|w| w.stamp <= ended.through && (!w.warned || !ended.retrying)) {
                    if !ended.retrying && topic.kind == SignalKind::Event && watch.got < topic.seq {
                        more = true;
                        continue;
                    }
                    let issue = Content::Failed { failure: ended.failure.clone(), retrying: ended.retrying };
                    if !push(watch, watch.got, issue) {
                        return (found, true);
                    }
                }
            }
        }
        (found, more)
    }

    pub fn waiting(&self, plugin: &str, provider: &dyn Fn(&str) -> Option<Arc<str>>) -> bool {
        lock(&self.tables).topics.iter().any(|(key, topic)| {
            topic.subs.get(plugin).is_some_and(|sub| {
                let latest = match topic.kind {
                    SignalKind::State => provider(&key.service)
                        .and_then(|now| topic.last.get(&now))
                        .map_or(0, |item| item.seq),
                    SignalKind::Event => topic.seq,
                    _ => return false,
                };
                sub.watches.iter().any(|watch| watch.got < latest)
            })
        })
    }

    pub fn received(&self, plugin: &str, receipts: &[Receipt]) -> Vec<u64> {
        let mut tables = lock(&self.tables);
        let mut confirmations = Vec::new();
        let mut ended = Vec::new();
        for receipt in receipts {
            let Some(topic) = tables.topics.get_mut(&receipt.key) else {
                continue;
            };
            let Some(sub) = topic.subs.get_mut(plugin) else {
                continue;
            };
            let Some(watch) = sub.watches.iter_mut().find(|w| w.stamp == receipt.stamp) else {
                continue;
            };
            if let Some((generation, retrying)) = receipt.failure {
                if topic.source.as_ref().is_some_and(|s| s.generation == generation) {
                    watch.warned = true;
                    if !retrying {
                        ended.push(watch.id);
                    }
                }
            } else {
                watch.got = watch.got.max(receipt.seq);
                if let Some(confirm) = &receipt.confirm
                    && sub.watches.iter().all(|w| w.got >= receipt.seq)
                {
                    confirmations.push(confirm);
                }
                topic.trim(&self.limits);
            }
        }
        drop(tables);
        for confirm in confirmations {
            confirm();
        }
        ended
    }

    pub fn crashed_on(&self, plugin: &str, receipts: &[Receipt]) {
        let mut tables = lock(&self.tables);
        for receipt in receipts.iter().filter(|r| r.event) {
            let Some(sub) = tables.topics.get_mut(&receipt.key)
                .and_then(|topic| topic.subs.get_mut(plugin))
            else {
                continue;
            };
            if !sub.watches.iter().any(|w| w.stamp == receipt.stamp) {
                continue;
            }
            if receipt.retry {
                sub.skipped = receipt.seq;
            } else {
                sub.retry_through = sub.retry_through.max(receipt.seq);
            }
        }
    }

    pub fn park(&self, plugin: &str) {
        for topic in lock(&self.tables).topics.values_mut() {
            if let Some(sub) = topic.subs.get_mut(plugin) {
                for watch in &mut sub.watches {
                    watch.run = None;
                }
            }
        }
    }

    pub fn drop_parked(&self, plugin: &str) {
        self.sweep(|_, topic| {
            if let Some(sub) = topic.subs.get_mut(plugin) {
                sub.watches.retain(|watch| watch.run.is_some());
                if sub.watches.is_empty() {
                    topic.subs.remove(plugin);
                }
            }
        });
    }

    pub fn let_go(&self, plugin: &str) {
        self.sweep(|key, topic| {
            if key.owner.is_some() && topic.kind == SignalKind::State {
                topic.subs.remove(plugin);
            }
        });
    }

    pub fn room_for_memory(&self, plugin: &Arc<str>, size: usize) -> bool {
        let tables = lock(&self.tables);
        let (bytes, memory) = tables
            .left
            .get(plugin)
            .map_or((0, 0), |now| (now.bytes, now.memory));
        size <= memory || bytes + size <= self.limits.state_bytes
    }

    pub fn holds_memory(&self, plugin: &Arc<str>, size: usize) {
        let mut tables = lock(&self.tables);
        tables.left.entry(Arc::clone(plugin)).or_default().memory = size;
    }

    pub fn leave(&self, plugin: &str) {
        self.sweep(|_, topic| {
            topic.subs.remove(plugin);
            topic.last.remove(plugin);
        });
        lock(&self.tables).left.remove(plugin);
    }

    fn sweep(&self, change: impl Fn(&Key, &mut Topic)) {
        let mut tables = lock(&self.tables);
        let Tables { topics, left, .. } = &mut *tables;
        topics.retain(|key, topic| {
            change(key, topic);
            topic.trim(&self.limits);
            let done = topic.done();
            if done {
                dropped(left, topic);
            }
            !done
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rang() -> Key {
        Key {
            service: "bells/v1".into(),
            signal: "rang".into(),
            param: "null".into(),
            owner: None,
        }
    }

    #[test]
    fn an_event_is_let_go_once_every_reader_has_it() {
        let hub = Hub::new(Limits::default());
        let key = rang();
        let [bell, one, two] = ["bell", "one", "two"].map(Arc::<str>::from);
        let ring = || {
            let told = hub.publish(&key, Publish {
                provider: &bell,
                source: None,
                confirm: None,
                active: true,
                kind: SignalKind::Event,
                path: Vec::new(),
                body: RawValue::from_string("5".into()).unwrap().into(),
                by_user: false,
            });
            told.unwrap().len()
        };
        let read = |plugin: &str| {
            let (found, more) = hub.collect(plugin, 1, &|_| None, 10, 4096);
            assert!(!more && found.iter().all(|one| matches!(one.content, Content::Signal(_))));
            let receipts: Vec<_> = found.into_iter().map(|one| one.receipt).collect();
            assert!(hub.received(plugin, &receipts).is_empty());
            receipts.len()
        };
        let held = || {
            let tables = lock(&hub.tables);
            let topic = &tables.topics[&key];
            (topic.events.len(), topic.bytes)
        };
        hub.watch(&one, 1, 7, &key, SignalKind::Event);
        hub.watch(&two, 1, 7, &key, SignalKind::Event);
        assert_eq!((ring(), read(&one), held()), (2, 1, (1, 1)));
        assert_eq!((read(&two), held()), (1, (0, 0)));
        assert_eq!((ring(), read(&one)), (2, 1));
        hub.park(&two);
        assert_eq!(held(), (1, 1));
        hub.drop_parked(&two);
        assert_eq!(held(), (0, 0));
        hub.watch(&two, 1, 7, &key, SignalKind::Event);
        assert_eq!((ring(), read(&one), held()), (2, 1, (1, 1)));
        hub.unwatch(&two, 7, &key);
        assert_eq!(held(), (0, 0));
        assert_eq!((ring(), read(&one), held()), (1, 1, (0, 0)));
        hub.listen(&key, SignalKind::Event, None, Arc::new(|_: &RawValue| {}));
        hub.unwatch(&one, 7, &key);
        assert_eq!((ring(), held()), (0, (0, 0)));
    }

    #[tokio::test]
    async fn old_source_endings_and_old_runs_cannot_detach_the_replacement() {
        let hub = Hub::new(Limits::default());
        let key = rang();
        let plugin = Arc::from("reader");
        let begin = |run| {
            hub.watch(&plugin, run, 7, &key, SignalKind::Event);
            let mut generation = 0;
            hub.start_source(&key, |id| {
                generation = id;
                tokio::spawn(std::future::pending::<()>()).abort_handle()
            });
            generation
        };
        let old = begin(1);
        hub.unwatch(&plugin, 7, &key);
        let current = begin(1);
        let failure = || Failure::new("offline", "ended");
        assert!(hub.source_ended(&key, old, failure(), false).is_none());
        let collect = |run| hub.collect(&plugin, run, &|_| None, 10, 4096).0;
        assert!(collect(1).is_empty());
        assert!(hub.source_ended(&key, current, failure(), true).is_some());
        let pending = collect(1).pop().unwrap();
        hub.park(&plugin);
        hub.watch(&plugin, 2, 7, &key, SignalKind::Event);
        assert!(hub.received(&plugin, &[pending.receipt]).is_empty());
        assert!(collect(1).is_empty());
        assert!(collect(2).is_empty());
        let next = hub.reconnect(&key, current).unwrap();
        assert!(hub.source_ended(&key, current, failure(), false).is_none());
        hub.source_ended(&key, next, failure(), false).unwrap();
        assert!(matches!(collect(2)[0].content, Content::Failed { retrying: false, .. }));
    }
}
