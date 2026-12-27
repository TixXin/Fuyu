use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::agents::{self, Buttons, Reading, Summary};
use crate::desk::Decision;
use crate::message::{Request, hex};

const PERSISTED: &str = "relay-pending.json";
const REMEMBERED: usize = 4096;
const AWAY: Duration = Duration::from_secs(15);

/// What the island shows for one request; answering it needs the same `digest`.
#[derive(Debug, Clone)]
pub struct Card {
    pub request: Request,
    pub digest: String,
    pub arrived_ms: u64,
    pub deadline_ms: u64,
    /// When false, hand it back at once without showing a card: a question, Codex reviewing its
    /// own approvals, or an agent that must ask in its own window.
    pub show: bool,
    pub summary: Summary,
    pub buttons: Buttons,
}

/// Why an answer was not given to the agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    Unknown,
    OtherContent,
    Late,
    Settled,
    /// Its relay is not connected, so nobody would get the answer.
    Away,
    /// The card's [`Buttons`] do not offer this one.
    Unsupported,
}

#[derive(Debug)]
enum State {
    Waiting { connection: u64, away_since_ms: Option<u64> },
    Answered(Option<Vec<u8>>),
    Delivered,
}

#[derive(Debug)]
struct Entry {
    card: Card,
    state: State,
}

#[derive(Debug)]
pub(crate) enum Arrival {
    New(Box<Card>, u64),
    Again(u64),
    Answered(Option<Vec<u8>>),
    Refused,
}

#[derive(Debug, Serialize, Deserialize)]
struct Saved {
    id: String,
    digest: String,
    arrived_ms: u64,
}

#[derive(Debug)]
pub(crate) struct Pending {
    entries: HashMap<String, Entry>,
    order: Vec<String>,
    earlier: HashMap<String, (String, u64)>,
    file: Option<PathBuf>,
    patience: Duration,
    connections: u64,
}

/// What an answer is bound to: the channel, its arguments and the exact bytes shown.
pub fn digest(request: &Request) -> String {
    let mut hasher = Sha256::new();
    hasher.update(request.channel.as_bytes());
    for arg in &request.args {
        hasher.update([0]);
        hasher.update(arg.as_bytes());
    }
    hasher.update([1]);
    hasher.update(&request.body);
    hex(hasher.finalize().as_slice())
}

impl Pending {
    pub fn new(home: Option<&Path>, patience: Duration) -> Self {
        let file = home.map(|home| home.join(PERSISTED));
        let earlier = file
            .as_deref()
            .and_then(|file| fs::read(file).ok())
            .and_then(|bytes| serde_json::from_slice::<Vec<Saved>>(&bytes).ok())
            .unwrap_or_default()
            .into_iter()
            .map(|saved| (saved.id, (saved.digest, saved.arrived_ms)))
            .collect();
        Self { entries: HashMap::new(), order: Vec::new(), earlier, file, patience, connections: 0 }
    }

    pub fn arrive(&mut self, request: &Request, reading: Reading, now_ms: u64) -> Arrival {
        let digest = digest(request);
        if let Some(entry) = self.entries.get_mut(&request.id) {
            if entry.card.digest != digest {
                return Arrival::Refused;
            }
            return match &mut entry.state {
                State::Waiting { connection, away_since_ms } => {
                    self.connections += 1;
                    *connection = self.connections;
                    *away_since_ms = None;
                    Arrival::Again(self.connections)
                }
                State::Answered(answer) => Arrival::Answered(answer.clone()),
                State::Delivered => Arrival::Refused,
            };
        }
        let arrived_ms = match self.earlier.remove(&request.id) {
            Some((before, _)) if before != digest => return Arrival::Refused,
            Some((_, arrived_ms)) => arrived_ms,
            None => now_ms,
        };
        let deadline_ms = arrived_ms.saturating_add(self.patience.as_millis() as u64);
        if now_ms >= deadline_ms {
            return Arrival::Refused;
        }
        let Reading { show, summary, buttons } = reading;
        self.connections += 1;
        let connection = self.connections;
        let card = Card { request: request.clone(), digest, arrived_ms, deadline_ms, show, summary, buttons };
        self.entries.insert(
            request.id.clone(),
            Entry { card: card.clone(), state: State::Waiting { connection, away_since_ms: None } },
        );
        self.order.push(request.id.clone());
        self.forget();
        self.save();
        Arrival::New(Box::new(card), connection)
    }

    pub fn decide(&mut self, id: &str, shown: &str, decision: Decision, now_ms: u64) -> Result<(), Refusal> {
        let entry = self.entries.get_mut(id).ok_or(Refusal::Unknown)?;
        if entry.card.digest != shown {
            return Err(Refusal::OtherContent);
        }
        match entry.state {
            State::Waiting { away_since_ms: None, .. } => {}
            State::Waiting { .. } => return Err(Refusal::Away),
            _ => return Err(Refusal::Settled),
        }
        if now_ms >= entry.card.deadline_ms {
            return Err(Refusal::Late);
        }
        entry.state = State::Answered(answer(&entry.card, decision)?);
        self.save();
        Ok(())
    }

    pub fn hand_back_all(&mut self) -> Vec<String> {
        let mut told = Vec::new();
        for (id, entry) in &mut self.entries {
            if let State::Waiting { away_since_ms, .. } = entry.state {
                entry.state = State::Answered(answer(&entry.card, Decision::HandBack).ok().flatten());
                if away_since_ms.is_none() {
                    told.push(id.clone());
                }
            }
        }
        self.save();
        told
    }

    pub fn unsent(&self, id: &str) -> bool {
        self.entries.get(id).is_some_and(|entry| matches!(entry.state, State::Answered(_)))
    }

    pub fn answer(&self, id: &str) -> Option<Option<Vec<u8>>> {
        match &self.entries.get(id)?.state {
            State::Answered(answer) => Some(answer.clone()),
            _ => None,
        }
    }

    pub fn delivered(&mut self, id: &str) {
        if let Some(entry) = self.entries.get_mut(id) {
            entry.state = State::Delivered;
            entry.card.request.body = Vec::new();
            self.save();
        }
    }

    pub fn away(&mut self, id: &str, connection: u64, now_ms: u64) {
        if let Some(Entry { state: State::Waiting { connection: current, away_since_ms }, .. }) = self.entries.get_mut(id)
            && *current == connection
        {
            away_since_ms.get_or_insert(now_ms);
        }
    }

    pub fn waiting(&self) -> bool {
        self.entries.values().any(|entry| matches!(entry.state, State::Waiting { .. }))
    }

    pub fn lapsed(&mut self, now_ms: u64) -> Vec<String> {
        let away = AWAY.as_millis() as u64;
        let mut lapsed = Vec::new();
        for (id, entry) in &mut self.entries {
            let State::Waiting { away_since_ms, .. } = entry.state else { continue };
            let gone = away_since_ms.is_some_and(|since| now_ms.saturating_sub(since) >= away);
            if gone || now_ms >= entry.card.deadline_ms {
                entry.state = State::Answered(answer(&entry.card, Decision::HandBack).ok().flatten());
                lapsed.push(id.clone());
            }
        }
        if !lapsed.is_empty() {
            self.save();
        }
        lapsed
    }

    fn forget(&mut self) {
        while self.order.len() > REMEMBERED {
            let over = |id: &String| {
                self.entries.get(id).is_none_or(|entry| !matches!(entry.state, State::Waiting { .. }))
            };
            let Some(at) = self.order.iter().position(over) else { return };
            let oldest = self.order.remove(at);
            self.entries.remove(&oldest);
        }
    }

    fn still_due(&self, arrived_ms: u64) -> bool {
        let patience = self.patience.as_millis() as u64;
        crate::desk::now_ms() < arrived_ms.saturating_add(patience)
    }

    fn save(&self) {
        let Some(file) = &self.file else { return };
        let waiting: Vec<Saved> = self
            .entries
            .values()
            .filter(|entry| matches!(entry.state, State::Waiting { .. }))
            .map(|entry| Saved { id: entry.card.request.id.clone(), digest: entry.card.digest.clone(), arrived_ms: entry.card.arrived_ms })
            .chain(self.earlier.iter().filter(|(_, (_, arrived_ms))| self.still_due(*arrived_ms)).map(|(id, (digest, arrived_ms))| {
                Saved { id: id.clone(), digest: digest.clone(), arrived_ms: *arrived_ms }
            }))
            .collect();
        let Ok(bytes) = serde_json::to_vec(&waiting) else { return };
        let temporary = file.with_extension("tmp");
        if fs::write(&temporary, bytes).is_ok() {
            fs::rename(temporary, file).ok();
        }
    }
}

fn answer(card: &Card, decision: Decision) -> Result<Option<Vec<u8>>, Refusal> {
    let offered = |offered: bool, bytes: Option<Vec<u8>>| match bytes.filter(|_| offered) {
        Some(bytes) => Ok(Some(bytes)),
        None => Err(Refusal::Unsupported),
    };
    match decision {
        Decision::Allow => offered(card.buttons.allow, agents::allow(&card.request)),
        Decision::Deny(reason) => offered(card.buttons.deny, agents::deny(&card.request, reason.as_deref())),
        Decision::Answer(bytes) => offered(std::str::from_utf8(&card.request.body).is_ok(), Some(bytes)),
        Decision::HandBack => Ok(agents::hand_back(&card.request).filter(|_| card.show)),
        Decision::Silent => Ok(None),
    }
}
