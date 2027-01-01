mod owner;
mod resume;

use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    sync::Arc,
};

use serde::{Deserialize, Serialize};

use crate::{
    kernel::{Kernel, Which},
    lock,
    news::News,
    paper::{Loaded, Paper, Written},
    roster::{Entry, Why},
    shared::Shared,
    unit::{Msg, Status},
};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Hunt {
    pub suspects: Vec<String>,
    pub paused: Vec<String>,
    pub step: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Verdict {
    Again(Hunt),
    Found(String),
    NoPlugin,
}

#[derive(Default, Serialize, Deserialize)]
struct Saved {
    hunt: Option<Hunt>,
}

impl Written for Saved {
    fn parse(bytes: &[u8]) -> Option<Self> {
        serde_json::from_slice(bytes).ok()
    }
}

#[derive(Default)]
pub(crate) struct Hunting {
    paper: Paper,
    now: Option<Hunt>,
    owners: BTreeMap<String, owner::Owner>,
    pauses: BTreeMap<Arc<str>, Arc<resume::Pause>>,
    restored: BTreeMap<String, Entry>,
}

impl Hunting {
    pub fn load(path: PathBuf) -> (Self, Loaded) {
        let (paper, saved, loaded) = Paper::open::<Saved>(path.clone());
        let now = saved.hunt;
        let (restored, owners) = now.as_ref().map(|hunt| resume::restored(&path, hunt)).unwrap_or_default();
        (Self { paper, now, owners, pauses: BTreeMap::new(), restored }, loaded)
    }

    fn set(&mut self, next: Option<Hunt>) -> Result<(), String> {
        let saved = Saved { hunt: next };
        let bytes = serde_json::to_vec_pretty(&saved).map_err(|error| error.to_string())?;
        self.paper.save(&bytes).map_err(|error| error.to_string())?;
        self.now = saved.hunt;
        if self.now.is_none() {
            self.owners.clear();
        }
        Ok(())
    }

    pub fn now(&self) -> Option<&Hunt> {
        self.now.as_ref()
    }
}

impl Hunt {
    fn begin(suspects: Vec<String>) -> Self {
        Self {
            paused: suspects.clone(),
            suspects,
            step: 1,
        }
    }

    fn answered(self, still_bad: bool) -> Verdict {
        let first = self.paused.len() == self.suspects.len();
        if first && still_bad {
            return Verdict::NoPlugin;
        }
        let mut left: Vec<String> = self
            .suspects
            .into_iter()
            .filter(|id| first || self.paused.contains(id) != still_bad)
            .collect();
        match left.len() {
            0 => Verdict::NoPlugin,
            1 => Verdict::Found(left.remove(0)),
            many => Verdict::Again(Self {
                paused: left[..many / 2].to_vec(),
                suspects: left,
                step: self.step + 1,
            }),
        }
    }
}

impl Shared {
    async fn pause_one(&self, id: &Arc<str>) -> Result<(), String> {
        let gate = {
            let mut book = lock(&self.book);
            let Some(owner) = book.hunting.owners.get(&**id) else { return Ok(()) };
            if !book.units.contains_key(id) && owner.current(self, &book, id) {
                let entry = book.roster.plugins[&**id].clone();
                book.hunting.restored.insert(id.to_string(), entry);
                book.roster.paused.insert(id.to_string());
                return Ok(());
            }
            owner.gate()
        };
        let Some(gate) = gate else { return Ok(()) };
        let _one_at_a_time = self.hunt_gate(id, &gate).await?;
        {
            let book = lock(&self.book);
            let Some(unit) = book.units.get(id) else { return Ok(()) };
            if !book.hunting.owners.get(&**id).is_some_and(|owner| owner.current(self, &book, id))
                || (matches!(*lock(&unit.status), Status::Broken { .. })
                    && !book.roster.missing_runtime.contains(&**id))
            {
                return Ok(());
            }
        }
        self.ask_unit(id, |done| Msg::Off { why: Some(Why::Paused), done }).await?
    }

    async fn pause_only(self: &Arc<Self>, paused: &[String]) -> Result<(), String> {
        let which = *lock(&self.started);
        let (stop, resume) = {
            let mut book = lock(&self.book);
            book.prepare_resumes();
            let before = &book.roster.paused;
            let mut next: BTreeSet<String> = paused.iter().cloned().collect();
            for (id, entry) in &book.roster.plugins {
                if before.contains(id) && (entry.updating.is_some() || resume::safe_paused(which, entry)) {
                    next.insert(id.clone());
                }
            }
            let stop: Vec<Arc<str>> = next
                .difference(before)
                .map(|id| id.as_str().into())
                .collect();
            let resume: Vec<_> = before
                .difference(&next)
                .filter_map(|id| book.hunting.pauses.get(id.as_str()).cloned())
                .collect();
            (stop, resume)
        };
        let mut result = Ok(());
        for id in stop {
            result = result.and(self.pause_one(&id).await);
        }
        for pause in resume {
            result = result.and(self.resume_hunt_pause(&pause).await);
        }
        self.holder_changed();
        self.tell(News::Plugins);
        result
    }

    async fn finish_hunt(self: &Arc<Self>) -> Result<(), String> {
        lock(&self.book).hunting.set(None)?;
        self.pause_only(&[]).await
    }

    async fn changed_hunt<T>(self: &Arc<Self>) -> Result<T, String> {
        match self.finish_hunt().await {
            Ok(()) => Err(owner::CHANGED.into()),
            Err(error) => Err(format!("{} {error}", owner::CHANGED)),
        }
    }

    async fn apply_step(self: &Arc<Self>, hunt: &Hunt) -> Result<(), String> {
        self.pause_only(&hunt.paused).await?;
        if !lock(&self.book).hunt_current(self) {
            return self.changed_hunt().await;
        }
        Ok(())
    }

    async fn answer_hunt(self: &Arc<Self>, still_bad: bool) -> Result<Verdict, String> {
        let _one_at_a_time = self.hunting.lock().await;
        let verdict = {
            let mut book = lock(&self.book);
            let hunt = book.hunting.now().cloned().ok_or("nothing is being searched")?;
            book.bind_hunt();
            let verdict = hunt.answered(still_bad);
            if matches!(verdict, Verdict::Found(_)) || book.hunt_current(self) {
                if let Verdict::Again(next) = &verdict {
                    book.hunting.set(Some(next.clone()))?;
                }
                Some(verdict)
            } else {
                None
            }
        };
        let Some(verdict) = verdict else { return self.changed_hunt().await };
        match &verdict {
            Verdict::Again(next) => self.apply_step(next).await?,
            Verdict::NoPlugin => self.finish_hunt().await?,
            Verdict::Found(id) => {
                let Some(live) = self.stop_found(&Arc::from(id.as_str())).await? else {
                    return self.changed_hunt().await;
                };
                self.finish_hunt().await?;
                if !self.still_found(id, &live) {
                    return Err(owner::CHANGED.into());
                }
            }
        }
        Ok(verdict)
    }
}

impl Kernel {
    pub fn hunt(&self) -> Option<Hunt> {
        lock(&self.0.book).hunting.now().cloned()
    }

    pub async fn begin_hunt(&self) -> Result<Hunt, String> {
        self.steadily(|shared| async move {
            let _one_at_a_time = shared.hunting.lock().await;
            let which = *lock(&shared.started);
            let allowed = |entry: &Entry| match which {
                Which::All | Which::Nothing => true,
                Which::Official | Which::OfficialBefore => entry.official,
            };
            let hunt = {
                let mut book = lock(&shared.book);
                let on = book.roster.plugins.iter();
                let suspects: Vec<String> = on
                    .filter(|(_, entry)| {
                        entry.off.is_none() && allowed(entry) && crate::supports_runtime(entry.runtime)
                    })
                    .map(|(id, _)| id.clone())
                    .collect();
                if suspects.is_empty() {
                    return Err("no plugin is on".into());
                }
                let hunt = Hunt::begin(suspects);
                book.start_hunt(&hunt)?;
                hunt
            };
            shared.apply_step(&hunt).await?;
            Ok(hunt)
        })
        .await
    }

    pub async fn answer_hunt(&self, still_bad: bool) -> Result<Verdict, String> {
        self.steadily(move |shared| async move { shared.answer_hunt(still_bad).await })
            .await
    }

    pub async fn end_hunt(&self) -> Result<(), String> {
        self.steadily(|shared| async move {
            let _one_at_a_time = shared.hunting.lock().await;
            shared.finish_hunt().await
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn search(count: usize, bad: Option<usize>) -> (Verdict, u32) {
        let all: Vec<String> = (0..count).map(|number| number.to_string()).collect();
        let bad = bad.map(|bad| bad.to_string());
        let mut hunt = Hunt::begin(all);
        loop {
            let step = hunt.step;
            let still = bad.as_ref().is_none_or(|bad| !hunt.paused.contains(bad));
            match hunt.answered(still) {
                Verdict::Again(next) => hunt = next,
                verdict => return (verdict, step),
            }
        }
    }

    #[test]
    fn whichever_plugin_it_is_it_is_found_in_a_few_steps() {
        for count in 1..=33 {
            for bad in 0..count {
                let (verdict, steps) = search(count, Some(bad));
                assert_eq!(verdict, Verdict::Found(bad.to_string()));
                assert!(steps <= 7, "{count} {bad} {steps}");
            }
            assert_eq!(search(count, None), (Verdict::NoPlugin, 1));
        }
    }
}
