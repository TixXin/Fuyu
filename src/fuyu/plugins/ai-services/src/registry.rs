use std::collections::{BTreeMap, BTreeSet};

use fuyu_contracts_ai::engines::{Answer, Engine, MAX_ENGINES, Taken};
use serde::{Deserialize, Serialize};

use crate::providers::{find, is_engine_id};

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Added {
    pub plugin: String,
    pub engine: Engine,
    pub gone: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage {
    Waiting,
    Taken,
    Done(Answer),
}

struct Job {
    plugin: String,
    work: Taken,
    stage: Stage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    BadId,
    Theirs,
    Full,
}

#[derive(Default)]
pub struct Registry {
    pub added: Vec<Added>,
    jobs: BTreeMap<u64, Job>,
    last: u64,
    put_since: BTreeSet<String>,
}

impl Registry {
    pub fn find(&self, id: &str) -> Option<&Added> {
        self.added.iter().find(|added| added.engine.id == id)
    }

    pub fn put(&mut self, plugin: &str, mut engine: Engine) -> Result<bool, Refusal> {
        if !is_engine_id(&engine.id) {
            return Err(Refusal::BadId);
        }
        if find(&engine.id).is_some() || self.find(&engine.id).is_some_and(|added| added.plugin != plugin && !added.gone) {
            return Err(Refusal::Theirs);
        }
        self.put_since.insert(plugin.to_owned());
        for name in [&mut engine.name.zh, &mut engine.name.en] {
            *name = name.trim().chars().take(80).collect();
            if name.is_empty() {
                name.clone_from(&engine.id);
            }
        }
        engine.model = engine.model.map(|model| model.trim().to_owned()).filter(|model| !model.is_empty());
        let added = Added { plugin: plugin.to_owned(), engine, gone: false };
        if self.added.len() >= MAX_ENGINES && self.find(&added.engine.id).is_none() {
            let gone = self.added.iter().position(|added| added.gone).ok_or(Refusal::Full)?;
            self.added.remove(gone);
        }
        match self.added.iter_mut().find(|known| known.engine.id == added.engine.id) {
            Some(known) if *known == added => return Ok(false),
            Some(known) => *known = added,
            None => self.added.push(added),
        }
        Ok(true)
    }

    pub fn remove(&mut self, plugin: &str, id: &str) -> bool {
        let before = self.added.len();
        self.added.retain(|added| added.plugin != plugin || added.engine.id != id);
        before != self.added.len()
    }

    pub fn start_asking(&mut self) {
        self.put_since.clear();
    }

    pub fn keep_only(&mut self, on: &BTreeSet<String>) {
        let stays = |plugin: &String| on.contains(plugin) || self.put_since.contains(plugin);
        self.added.retain(|added| stays(&added.plugin));
        self.jobs.retain(|_, job| stays(&job.plugin));
    }

    pub fn set_gone(&mut self, id: &str, gone: bool) {
        if let Some(added) = self.added.iter_mut().find(|added| added.engine.id == id) {
            added.gone = gone;
        }
    }

    pub fn open(&mut self, plugin: &str, work: Taken) -> u64 {
        self.last += 1;
        self.jobs.insert(self.last, Job { plugin: plugin.to_owned(), work, stage: Stage::Waiting });
        self.last
    }

    pub fn take(&mut self, plugin: &str, job: u64) -> Option<Taken> {
        let job = self.jobs.get_mut(&job).filter(|job| job.plugin == plugin && job.stage == Stage::Waiting)?;
        job.stage = Stage::Taken;
        let work = job.work.clone();
        self.set_gone(&work.engine, false);
        Some(work)
    }

    pub fn answer(&mut self, plugin: &str, answer: Answer) -> bool {
        match self.jobs.get_mut(&answer.job).filter(|job| job.plugin == plugin && job.stage == Stage::Taken) {
            Some(job) => {
                job.stage = Stage::Done(answer);
                true
            }
            None => false,
        }
    }

    pub fn stage(&self, job: u64) -> Option<&Stage> {
        self.jobs.get(&job).map(|job| &job.stage)
    }

    pub fn close(&mut self, job: u64) -> bool {
        self.jobs.remove(&job).is_some_and(|job| !matches!(job.stage, Stage::Done(_)))
    }
}
