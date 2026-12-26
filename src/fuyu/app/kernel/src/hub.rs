use std::{
    collections::{BTreeSet, HashMap, VecDeque},
    sync::{Arc, Mutex},
};

use fuyu_api::SignalKind;
use serde_json::value::RawValue;
use tokio::{task::AbortHandle, time::Instant};

use crate::{limits::Limits, lock, shared::SYSTEM};

const NAME_LIMIT: usize = 64;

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
    pub path: Vec<Arc<str>>,
    pub body: Arc<RawValue>,
    pub by_user: Option<Instant>,
}

pub(crate) struct Delivery {
    pub key: Key,
    pub watch: u64,
    pub item: Item,
    pub event: bool,
}

#[derive(Default)]
struct Sub {
    watches: Vec<u64>,
    fresh: BTreeSet<u64>,
    got: u64,
    tried: u64,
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
    source: Option<AbortHandle>,
    provider: Option<Arc<str>>,
}

impl Drop for Topic {
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            source.abort();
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

    fn trim(&mut self, limits: &Limits) {
        while self.events.front().is_some_and(|(at, _)| {
            at.elapsed() > limits.events_for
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

    pub fn watch(&self, plugin: &Arc<str>, watch: u64, key: &Key, kind: SignalKind) -> bool {
        let mut tables = lock(&self.tables);
        let topic = tables
            .topics
            .entry(key.clone())
            .or_insert_with(|| Topic::new(kind));
        let first = topic.unused();
        let now = topic.seq;
        let sub = topic.subs.entry(Arc::clone(plugin)).or_insert_with(|| Sub {
            got: now,
            ..Sub::default()
        });
        sub.watches.push(watch);
        sub.fresh.insert(watch);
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
        let first = topic.unused();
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

    pub fn sourced(&self, key: &Key, source: AbortHandle) {
        match lock(&self.tables).topics.get_mut(key) {
            Some(topic) => {
                if let Some(old) = topic.source.replace(source) {
                    old.abort();
                }
            }
            None => source.abort(),
        }
    }

    pub fn source_ended(&self, key: &Key) -> Vec<(Arc<str>, u64)> {
        let mut told = Vec::new();
        if let Some(topic) = lock(&self.tables).remove(key) {
            for (plugin, sub) in &topic.subs {
                told.extend(sub.watches.iter().map(|watch| (Arc::clone(plugin), *watch)));
            }
        }
        told
    }

    pub fn unwatch(&self, plugin: &str, watch: u64, key: &Key) {
        let mut tables = lock(&self.tables);
        let Some(topic) = tables.topics.get_mut(key) else {
            return;
        };
        if let Some(sub) = topic.subs.get_mut(plugin) {
            sub.watches.retain(|known| *known != watch);
            sub.fresh.remove(&watch);
            if sub.watches.is_empty() {
                topic.subs.remove(plugin);
            }
        }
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
        topic.kind = publish.kind;
        let starts =
            publish.kind == SignalKind::State && !topic.last.contains_key(publish.provider);
        topic.seq += 1;
        let item = Item {
            seq: topic.seq,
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
            SignalKind::Event if publish.active => {
                topic.bytes += item.body.get().len();
                topic.events.push_back((Instant::now(), item.clone()));
                topic.trim(&self.limits);
            }
            SignalKind::Event | SignalKind::Unknown => return Ok(Vec::new()),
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
        provider: &dyn Fn(&str) -> Option<Arc<str>>,
        most: usize,
        room: usize,
    ) -> (Vec<Delivery>, bool) {
        let mut found = Vec::new();
        let (mut size, mut more) = (0, false);
        let mut fits = |found: &[Delivery], item: &Item, watches: usize| {
            let next = size + item.body.get().len() * watches;
            let fits = found.is_empty() || found.len() < most && next <= room;
            if fits {
                size = next;
            }
            more |= !fits;
            fits
        };
        for (key, topic) in &mut lock(&self.tables).topics {
            topic.trim(&self.limits);
            let Some(sub) = topic.subs.get_mut(plugin) else {
                continue;
            };
            if sub.watches.is_empty() {
                continue;
            }
            if topic.kind == SignalKind::State {
                let Some(item) = provider(&key.service).and_then(|now| topic.last.get(&now)) else {
                    continue;
                };
                let watches: Vec<u64> = sub
                    .watches
                    .iter()
                    .copied()
                    .filter(|watch| item.seq > sub.got || sub.fresh.contains(watch))
                    .collect();
                if watches.is_empty() || !fits(&found, item, watches.len()) {
                    continue;
                }
                for watch in watches {
                    found.push(Delivery {
                        key: key.clone(),
                        watch,
                        item: item.clone(),
                        event: false,
                    });
                }
                sub.got = sub.got.max(item.seq);
                sub.fresh.clear();
                continue;
            }
            for (_, item) in topic.events.iter().filter(|(_, item)| item.seq > sub.got) {
                if !fits(&found, item, sub.watches.len()) {
                    break;
                }
                for watch in &sub.watches {
                    found.push(Delivery {
                        key: key.clone(),
                        watch: *watch,
                        item: item.clone(),
                        event: true,
                    });
                }
            }
        }
        (found, more)
    }

    pub fn waiting(&self, plugin: &str, provider: &dyn Fn(&str) -> Option<Arc<str>>) -> bool {
        lock(&self.tables).topics.iter().any(|(key, topic)| {
            topic.subs.get(plugin).is_some_and(|sub| match topic.kind {
                SignalKind::State => provider(&key.service)
                    .and_then(|now| topic.last.get(&now))
                    .is_some_and(|item| item.seq > sub.got),
                SignalKind::Event => topic.events.iter().any(|(_, item)| item.seq > sub.got),
                SignalKind::Unknown => false,
            })
        })
    }

    pub fn received(&self, plugin: &str, events: &[(Key, u64)]) {
        let mut tables = lock(&self.tables);
        for (key, seq) in events {
            if let Some(sub) = tables
                .topics
                .get_mut(key)
                .and_then(|topic| topic.subs.get_mut(plugin))
            {
                sub.got = sub.got.max(*seq);
            }
        }
    }

    pub fn crashed_on(&self, plugin: &str, events: &[(Key, u64)]) {
        let mut tables = lock(&self.tables);
        for (key, seq) in events {
            if let Some(sub) = tables
                .topics
                .get_mut(key)
                .and_then(|topic| topic.subs.get_mut(plugin))
            {
                if *seq <= sub.tried {
                    sub.got = sub.got.max(*seq);
                } else {
                    sub.tried = *seq;
                }
            }
        }
    }

    pub fn park(&self, plugin: &str) {
        for topic in lock(&self.tables).topics.values_mut() {
            if let Some(sub) = topic.subs.get_mut(plugin) {
                sub.watches.clear();
                sub.fresh.clear();
            }
        }
    }

    pub fn drop_parked(&self, plugin: &str) {
        self.sweep(|_, topic| {
            if topic
                .subs
                .get(plugin)
                .is_some_and(|sub| sub.watches.is_empty())
            {
                topic.subs.remove(plugin);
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
            let done = topic.done();
            if done {
                dropped(left, topic);
            }
            !done
        });
    }
}
