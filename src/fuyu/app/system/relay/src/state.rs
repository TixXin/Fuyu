use std::{
    collections::{BTreeMap, HashMap, VecDeque},
    time::{Duration, Instant},
};

use fuyu_system_relay::{Asked, Listen, Told};

const REPORTS: usize = 200;

pub struct Held {
    pub asked: Asked,
    pub owner: Option<String>,
    since: Instant,
}

pub struct Dropped {
    pub id: String,
    pub digest: String,
}

#[derive(Default)]
pub struct State {
    takers: HashMap<(String, String), String>,
    held: BTreeMap<String, Held>,
    reports: VecDeque<Told>,
}

impl State {
    pub fn taker(&self, channel: &str, args: &[String]) -> Option<String> {
        let agent = args.first().cloned().unwrap_or_default();
        self.takers.get(&(channel.to_owned(), agent)).cloned()
    }

    pub fn take(&mut self, owner: &str, listen: &Listen) -> Option<Vec<Asked>> {
        let held = |channel: &String| {
            self.takers.get(&(channel.clone(), listen.agent.clone())).is_some_and(|taker| taker != owner)
        };
        if listen.channels.iter().any(held) {
            return None;
        }
        for channel in &listen.channels {
            self.takers.insert((channel.clone(), listen.agent.clone()), owner.to_owned());
        }
        let mut adopted = Vec::new();
        let takers = &self.takers;
        for held in self.held.values_mut() {
            let agent = held.asked.args.first().cloned().unwrap_or_default();
            let taker = takers.get(&(held.asked.channel.clone(), agent));
            if held.owner.is_none() && taker.is_some_and(|taker| taker == owner) {
                held.owner = Some(owner.to_owned());
                adopted.push(held.asked.clone());
            }
        }
        Some(adopted)
    }

    pub fn hold(&mut self, asked: Asked, now: Instant) -> Option<String> {
        let owner = self.taker(&asked.channel, &asked.args);
        self.held.insert(asked.id.clone(), Held { asked, owner: owner.clone(), since: now });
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
        Some((held.asked.channel.clone(), held.asked.args.first().cloned().unwrap_or_default()))
    }

    pub fn remove(&mut self, id: &str) -> Option<Held> {
        self.held.remove(id)
    }

    pub fn unclaimed(&mut self, now: Instant, grace: Duration) -> Vec<Asked> {
        let gone: Vec<String> = self
            .held
            .iter()
            .filter(|(_, held)| held.owner.is_none() && now.saturating_duration_since(held.since) >= grace)
            .map(|(id, _)| id.clone())
            .collect();
        gone.iter().filter_map(|id| self.held.remove(id)).map(|held| held.asked).collect()
    }

    pub fn release(&mut self, owner: &str) -> Vec<Dropped> {
        self.takers.retain(|_, taker| taker != owner);
        let owned: Vec<String> = self.held.iter().filter(|(_, held)| held.owner.as_deref() == Some(owner)).map(|(id, _)| id.clone()).collect();
        owned
            .iter()
            .filter_map(|id| self.held.remove(id))
            .map(|held| Dropped { id: held.asked.id, digest: held.asked.digest })
            .collect()
    }

    pub fn keep_report(&mut self, told: Told) {
        self.reports.push_back(told);
        while self.reports.len() > REPORTS {
            self.reports.pop_front();
        }
    }

    pub fn reports_for(&mut self, owner: &str) -> Vec<Told> {
        let (mine, others): (VecDeque<Told>, VecDeque<Told>) = std::mem::take(&mut self.reports)
            .into_iter()
            .partition(|told| self.taker(&told.channel, &told.args).as_deref() == Some(owner));
        self.reports = others;
        mine.into()
    }
}
