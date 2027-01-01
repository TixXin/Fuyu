
use fuyu_contracts_agents::{Session, Status, agents::Key, jump::ENV};
use fuyu_plugin::{api::SmallMap, sort_few};
use serde::{Deserialize, Serialize};

use crate::nest;
use crate::page::arrange::is_helper;
use crate::rules::Rules;

pub const MOST_PER_PLUGIN: usize = 100;
pub const MOST: usize = 240;
pub const MOST_SEEN: usize = 300;
pub const MOST_HIDDEN: usize = 200;
pub const MOST_LOCAL: usize = 12;

const ID: usize = 128;
const AGENT: usize = 32;
const TITLE: usize = 120;
const FOLDER: usize = 520;
const DETAIL: usize = 200;
const PROMPT: usize = 200;
const LINK: usize = 256;
const RECORD: usize = 1_024;
const PROCESSES: usize = 16;
const WORD: usize = 520;

fn waits(session: &Session) -> bool {
    session.status == Status::Waiting || (session.status == Status::Done && session.your_turn)
}

fn busy(session: &Session) -> bool {
    !session.ended && !session.stale && (session.status == Status::Working || waits(session))
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Kept {
    pub session: Session,
    pub turn_ms: u64,
    pub over: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct List {
    #[serde(skip)]
    put: u64,
    pub sessions: Vec<Kept>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Book {
    pub lists: SmallMap<String, List>,
    seen: Vec<(String, u64)>,
    hidden: Vec<(String, u64)>,
    pinned: Vec<(String, u64)>,
    since: u64,
    #[serde(skip)]
    order: u64,
}

pub fn name(session: &Session) -> String {
    format!("{}/{}", session.agent, session.id)
}

pub fn key_of(name: &str) -> Option<Key> {
    let (agent, id) = name.split_once('/')?;
    Some(Key::new(agent.to_owned(), id.to_owned()))
}

fn named(key: &Key) -> String {
    format!("{}/{}", key.agent, key.id)
}

fn short(text: &mut String, most: usize) {
    if let Some((end, _)) = text.char_indices().nth(most) {
        text.truncate(end);
    }
}

fn clean(mut session: Session) -> Option<Session> {
    let long = |text: &str, most: usize| text.chars().count() > most;
    if session.id.is_empty()
        || long(&session.id, ID)
        || long(&session.agent, AGENT)
        || session.agent.contains('/')
    {
        return None;
    }
    short(&mut session.title, TITLE);
    short(&mut session.folder, FOLDER);
    short(&mut session.detail, DETAIL);
    short(&mut session.last_prompt, PROMPT);
    short(&mut session.last_reply, PROMPT);
    (session.listed, session.unseen, session.archived, session.pinned) = (false, false, false, false);
    if long(&session.parent_id, ID) {
        session.parent_id.clear();
    }
    session.your_turn &= session.status == Status::Done;
    if long(&session.record, RECORD) {
        session.record.clear();
    }
    if long(&session.link, LINK) {
        session.link.clear();
    }
    session.host.processes.truncate(PROCESSES);
    session
        .host
        .processes
        .iter_mut()
        .for_each(|process| short(&mut process.name, TITLE));
    session
        .host
        .env
        .retain(|key, value| ENV.contains(&key.as_str()) && !long(value, WORD));
    Some(session)
}

fn worth(kept: &Kept) -> (bool, bool, u64) {
    let session = &kept.session;
    let busy = session.status == Status::Working || waits(session);
    (busy && !session.ended, !session.ended, session.updated_ms)
}

fn advance(before: Option<&Kept>, session: Session) -> Kept {
    let (turn_ms, over) = match before {
        Some(old) if session.status == Status::Working && old.over => (session.updated_ms, false),
        Some(old) => (old.turn_ms, old.over),
        None => {
            let started = if session.started_ms == 0 {
                session.updated_ms
            } else {
                session.started_ms
            };
            (started, false)
        }
    };
    let turn_ms = match session.turn_ms {
        0 => turn_ms,
        told => told,
    };
    let over = match session.status {
        Status::Working => false,
        Status::Waiting => over,
        Status::Idle | Status::Done | Status::Failed => true,
        _ => false,
    };
    Kept {
        session,
        turn_ms,
        over,
    }
}

fn remember(list: &mut Vec<(String, u64)>, name: String, at: u64, most: usize) {
    list.retain(|(known, _)| *known != name);
    list.push((name, at));
    let spare = list.len().saturating_sub(most);
    list.drain(..spare);
}

fn at(list: &[(String, u64)], name: &str) -> Option<u64> {
    list.iter()
        .find(|(known, _)| known == name)
        .map(|(_, at)| *at)
}

impl Book {
    pub fn start(&mut self, now: u64) {
        if self.since == 0 {
            self.since = now;
        }
    }

    pub fn put(&mut self, plugin: &str, sessions: Vec<Session>) {
        self.order += 1;
        let before = self.lists.remove(plugin).unwrap_or_default();
        let mut latest: SmallMap<String, Session> = SmallMap::default();
        for session in sessions.into_iter().filter_map(clean) {
            let name = name(&session);
            if latest
                .get(&name)
                .is_none_or(|known| known.updated_ms <= session.updated_ms)
            {
                latest.insert(name, session);
            }
        }
        let mut kept: Vec<Kept> = latest
            .into_entries()
            .into_iter()
            .map(|(named, session)| advance(before.sessions.iter().find(|kept| name(&kept.session) == named), session))
            .collect();
        sort_few(&mut kept, |one, other| worth(other).cmp(&worth(one)));
        kept.truncate(MOST_PER_PLUGIN);
        if kept.is_empty() {
            return;
        }
        for one in &kept {
            let name = name(&one.session);
            if at(&self.hidden, &name).is_some_and(|since| one.turn_ms > since) {
                self.hidden.retain(|(known, _)| *known != name);
            }
        }
        self.lists.insert(
            plugin.to_owned(),
            List {
                put: self.order,
                sessions: kept,
            },
        );
        self.trim();
    }

    fn trim(&mut self) {
        let total: usize = self.lists.entries().iter().map(|(_, list)| list.sessions.len()).sum();
        for _ in MOST..total {
            let least = self
                .lists
                .entries()
                .iter()
                .flat_map(|(plugin, list)| {
                    list.sessions
                        .iter()
                        .enumerate()
                        .map(move |(index, kept)| (worth(kept), plugin, index))
                })
                .min()
                .map(|(_, plugin, index)| (plugin.clone(), index));
            let Some((plugin, index)) = least else { return };
            if let Some(list) = self.lists.get_mut(&plugin) {
                list.sessions.remove(index);
            }
        }
    }

    pub fn asking(&self) -> u64 {
        self.order
    }

    pub fn keep_only(&mut self, on: &[String], asked: u64) -> bool {
        let before = self.lists.entries().len();
        self.lists
            .retain(|plugin, list| list.put > asked || on.contains(plugin));
        self.lists.entries().len() != before
    }

    pub fn reported(&self) -> Vec<(String, String)> {
        let mut named: Vec<(String, String)> = Vec::new();
        for (plugin, list) in self.lists.entries() {
            for agent in list.sessions.iter().map(|kept| &kept.session.agent).filter(|agent| !agent.is_empty()) {
                if !named.iter().any(|(by, known)| by == plugin && known == agent) {
                    named.push((plugin.clone(), agent.clone()));
                }
            }
        }
        named
    }

    pub fn withdraw(&mut self, refused: &[(String, String)]) {
        self.lists.retain(|plugin, list| {
            list.sessions.retain(|kept| {
                !refused
                    .iter()
                    .any(|(by, agent)| by == plugin && *agent == kept.session.agent)
            });
            !list.sessions.is_empty()
        });
    }

    pub fn merged(&self) -> Vec<&Kept> {
        let mut one_each: SmallMap<(&str, &str), &Kept> = SmallMap::default();
        for kept in self.lists.entries().iter().flat_map(|(_, list)| &list.sessions) {
            let key = (kept.session.agent.as_str(), kept.session.id.as_str());
            if one_each
                .get(&key)
                .is_none_or(|known| known.session.updated_ms < kept.session.updated_ms)
            {
                one_each.insert(key, kept);
            }
        }
        let mut all: Vec<&Kept> = one_each.into_entries().into_iter().map(|(_, kept)| kept).collect();
        sort_few(&mut all, |one, other| other.session.updated_ms.cmp(&one.session.updated_ms));
        all
    }

    pub fn known(&self, rules: &Rules, now: u64) -> Vec<Session> {
        let merged = self.merged();
        let shows: Vec<bool> = merged
            .iter()
            .map(|kept| !self.is_archived(kept) && !rules.hides(&kept.session, now))
            .collect();
        let sessions: Vec<&Session> = merged.iter().map(|kept| &kept.session).collect();
        let holders = nest::parents(&sessions, &vec![true; sessions.len()]);
        let fits: Vec<bool> = (0..sessions.len())
            .map(|at| {
                let left = is_helper(sessions[at]) && !waits(sessions[at]) && !shows[nest::root(&holders, at)];
                shows[at] && !left
            })
            .collect();
        let parents = nest::parents(&sessions, &fits);
        let roots: Vec<usize> = (0..merged.len()).map(|at| nest::root(&parents, at)).collect();
        let mut active = vec![false; merged.len()];
        for (at, session) in sessions.iter().enumerate() {
            active[roots[at]] |= busy(session);
        }
        let waiting = (0..merged.len()).filter(|&at| roots[at] == at && fits[at] && !sessions[at].remote && active[at]).count();
        let mut busy_left = MOST_LOCAL;
        let mut idle_left = MOST_LOCAL.saturating_sub(waiting);
        let mut listed = vec![false; merged.len()];
        let mut known = Vec::with_capacity(merged.len());
        for at in nest::order(&parents) {
            let kept = merged[at];
            let mut session = kept.session.clone();
            session.unseen = self.unseen(kept);
            session.archived = self.is_archived(kept);
            session.pinned = self.is_pinned(&session);
            let held = session.pinned && !session.archived;
            listed[at] = held || (fits[at] && session.remote);
            if fits[at] && !held && !session.remote {
                listed[at] = if parents[at].is_some() {
                    listed[roots[at]]
                } else {
                    let left = if active[at] { &mut busy_left } else { &mut idle_left };
                    let room = *left > 0;
                    *left = left.saturating_sub(1);
                    room
                };
            }
            session.listed = listed[at];
            known.push(session);
        }
        known
    }

    fn is_pinned(&self, session: &Session) -> bool {
        at(&self.pinned, &name(session)).is_some()
    }

    fn find(&self, key: &Key) -> Option<&Kept> {
        self.merged()
            .into_iter()
            .find(|kept| kept.session.agent == key.agent && kept.session.id == key.id)
    }

    fn is_archived(&self, kept: &Kept) -> bool {
        at(&self.hidden, &name(&kept.session)).is_some_and(|since| kept.turn_ms <= since)
    }

    pub fn archive(&mut self, key: &Key) {
        let Some(turn) = self.find(key).map(|kept| kept.turn_ms) else {
            return;
        };
        remember(&mut self.hidden, named(key), turn, MOST_HIDDEN);
    }

    pub fn restore(&mut self, key: &Key) {
        let name = named(key);
        self.hidden.retain(|(known, _)| *known != name);
    }

    pub fn pin(&mut self, key: &Key, on: bool) {
        let name = named(key);
        if !on {
            self.pinned.retain(|(known, _)| *known != name);
        } else if self.find(key).is_some() {
            remember(&mut self.pinned, name, 0, MOST_HIDDEN);
        }
    }

    pub fn see(&mut self, key: &Key) {
        let Some(turn) = self.find(key).map(seen_as) else {
            return;
        };
        remember(&mut self.seen, named(key), turn, MOST_SEEN);
    }

    pub fn see_from(&mut self, plugin: &str, key: &Key) {
        let put = self.lists.get(plugin).is_some_and(|list| {
            list.sessions
                .iter()
                .any(|kept| kept.session.agent == key.agent && kept.session.id == key.id)
        });
        if put {
            self.see(key);
        }
    }

    pub fn is_unseen(&self, key: &Key) -> bool {
        self.find(key).is_some_and(|kept| self.unseen(kept))
    }

    fn unseen(&self, kept: &Kept) -> bool {
        let session = &kept.session;
        let over = session.ended && session.link.is_empty() && session.status == Status::Done && !session.your_turn;
        if over && !session.parent_id.is_empty() {
            return false;
        }
        let asks = waits(session) || session.status == Status::Failed;
        let done = session.status == Status::Done && session.updated_ms > self.since;
        (asks || done) && at(&self.seen, &name(session)) != Some(seen_as(kept))
    }
}

fn seen_as(kept: &Kept) -> u64 {
    if kept.session.status == Status::Waiting {
        kept.session.updated_ms
    } else {
        kept.turn_ms
    }
}
