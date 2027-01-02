use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque},
    time::{Duration, Instant},
};

use fuyu_system_relay::{Asked, Listen, Told};

const REPORTS: usize = 200;
const REPORT_BYTES: usize = 8 * 1024 * 1024;

pub struct Held {
    pub asked: Asked,
    pub owner: Option<String>,
    was_given: bool,
    since: Instant,
}

pub struct Dropped {
    pub id: String,
    pub digest: String,
    pub was_given: bool,
}

impl From<Held> for Dropped {
    fn from(held: Held) -> Self {
        Self { id: held.asked.id, digest: held.asked.digest, was_given: held.was_given }
    }
}

#[derive(Default)]
pub struct Moves {
    pub gone: Vec<(String, String)>,
    pub asked: Vec<(String, Asked)>,
    pub dropped: Vec<Dropped>,
}

#[derive(Default)]
pub struct State {
    named: HashMap<String, String>,
    wants: HashMap<String, HashSet<(String, String)>>,
    held: BTreeMap<String, Held>,
    reports: VecDeque<Told>,
}

pub fn agent_of(args: &[String]) -> String {
    args.first().cloned().unwrap_or_default()
}

impl State {
    pub fn name(&mut self, agent: &str, plugin: Option<String>) {
        match plugin {
            Some(plugin) => self.named.insert(agent.to_owned(), plugin),
            None => self.named.remove(agent),
        };
    }

    pub fn agents(&self) -> BTreeSet<String> {
        let wanted = self.wants.values().flatten().map(|(_, agent)| agent.clone());
        let held = self.held.values().map(|held| agent_of(&held.asked.args));
        let reported = self.reports.iter().map(|told| agent_of(&told.args));
        wanted.chain(held).chain(reported).collect()
    }

    pub fn want(&mut self, owner: &str, listen: &Listen) -> bool {
        let wants = self.wants.entry(owner.to_owned()).or_default();
        let before = wants.len();
        wants.extend(listen.channels.iter().map(|channel| (channel.clone(), listen.agent.clone())));
        wants.len() > before
    }

    pub fn taker(&self, channel: &str, args: &[String]) -> Option<String> {
        let agent = agent_of(args);
        let named = self.named.get(&agent)?;
        self.wants.get(named)?.contains(&(channel.to_owned(), agent)).then(|| named.clone())
    }

    pub fn passes_over(&self, channel: &str, args: &[String]) -> bool {
        let agent = agent_of(args);
        let Some(wants) = self.named.get(&agent).and_then(|named| self.wants.get(named)) else { return false };
        wants.iter().any(|(_, heard)| *heard == agent) && !wants.contains(&(channel.to_owned(), agent))
    }

    pub fn settle(&mut self, now: Instant) -> Moves {
        let mut moves = Moves::default();
        let mut nobody = Vec::new();
        let ids: Vec<String> = self.held.keys().cloned().collect();
        for id in ids {
            let Some(held) = self.held.get(&id) else { continue };
            let next = self.taker(&held.asked.channel, &held.asked.args);
            if next == held.owner {
                continue;
            }
            let named = self.named.contains_key(&agent_of(&held.asked.args));
            let Some(held) = self.held.get_mut(&id) else { continue };
            if let Some(was) = held.owner.take() {
                moves.gone.push((was, id.clone()));
                held.since = now;
                if !named {
                    nobody.push(id);
                    continue;
                }
            }
            if let Some(next) = next {
                moves.asked.push((next.clone(), held.asked.clone()));
                held.owner = Some(next);
                held.was_given = true;
            }
        }
        moves.asked.sort_by(|(_, a), (_, b)| (a.arrived_ms, &a.id).cmp(&(b.arrived_ms, &b.id)));
        moves.dropped = nobody.iter().filter_map(|id| self.held.remove(id)).map(Dropped::from).collect();
        moves
    }

    pub fn hold(&mut self, asked: Asked, now: Instant) -> Option<String> {
        let owner = self.taker(&asked.channel, &asked.args);
        let was_given = owner.is_some();
        self.held.insert(asked.id.clone(), Held { asked, owner: owner.clone(), was_given, since: now });
        owner
    }

    pub fn owned(&self, owner: &str) -> Vec<Asked> {
        let mut owned: Vec<Asked> =
            self.held.values().filter(|held| held.owner.as_deref() == Some(owner)).map(|held| held.asked.clone()).collect();
        owned.sort_by(|a, b| (a.arrived_ms, &a.id).cmp(&(b.arrived_ms, &b.id)));
        owned
    }

    pub fn of(&self, id: &str, owner: &str) -> Option<(String, String)> {
        let held = self.held.get(id).filter(|held| held.owner.as_deref() == Some(owner))?;
        Some((held.asked.channel.clone(), agent_of(&held.asked.args)))
    }

    pub fn waiting(&self, id: &str, digest: &str) -> Option<&Asked> {
        self.held.get(id).filter(|held| held.owner.is_some() && held.asked.digest == digest).map(|held| &held.asked)
    }

    pub fn has_id(&self, id: &str) -> bool {
        self.held.contains_key(id)
    }

    pub fn remove(&mut self, id: &str) -> Option<Held> {
        self.held.remove(id)
    }

    pub fn unclaimed_due(&self, grace: Duration) -> Option<Instant> {
        let waiting = self.held.values().filter(|held| held.owner.is_none());
        waiting.map(|held| held.since + grace).min()
    }

    pub fn unclaimed(&mut self, now: Instant, grace: Duration) -> Vec<Dropped> {
        let gone: Vec<String> = self
            .held
            .iter()
            .filter(|(_, held)| held.owner.is_none() && now.saturating_duration_since(held.since) >= grace)
            .map(|(id, _)| id.clone())
            .collect();
        gone.iter().filter_map(|id| self.held.remove(id)).map(Dropped::from).collect()
    }

    pub fn release(&mut self, owner: &str) -> Vec<Dropped> {
        self.wants.remove(owner);
        let owned: Vec<String> = self.held.iter().filter(|(_, held)| held.owner.as_deref() == Some(owner)).map(|(id, _)| id.clone()).collect();
        owned.iter().filter_map(|id| self.held.remove(id)).map(Dropped::from).collect()
    }

    pub fn keep_report(&mut self, told: Told) {
        self.reports.push_back(told);
        self.trim_reports();
    }

    pub fn keep_reports_front(&mut self, reports: Vec<Told>) {
        for told in reports.into_iter().rev() {
            self.reports.push_front(told);
        }
        self.trim_reports();
    }

    fn trim_reports(&mut self) {
        let mut bytes: usize = self.reports.iter().map(|told| told.body.len()).sum();
        while self.reports.len() > REPORTS || (bytes > REPORT_BYTES && self.reports.len() > 1) {
            let Some(oldest) = self.reports.pop_front() else { break };
            bytes -= oldest.body.len();
        }
    }

    pub fn reports_for(&mut self, owner: &str) -> Vec<Told> {
        let (mine, others): (VecDeque<Told>, VecDeque<Told>) = std::mem::take(&mut self.reports)
            .into_iter()
            .partition(|told| self.taker(&told.channel, &told.args).as_deref() == Some(owner));
        self.reports = others;
        mine.into()
    }

    #[cfg(test)]
    pub fn report_count(&self) -> usize {
        self.reports.len()
    }
}
