use std::{collections::BTreeSet, path::PathBuf, sync::Arc};

use serde::{Deserialize, Serialize};

use crate::{
    kernel::{Kernel, Which},
    lock,
    news::News,
    paper::{Loaded, Paper, Written},
    roster::Why,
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
}

impl Hunting {
    pub fn load(path: PathBuf) -> (Self, Loaded) {
        let (paper, saved, loaded) = Paper::open::<Saved>(path);
        let now = saved.hunt;
        (Self { paper, now }, loaded)
    }

    fn set(&mut self, next: Option<Hunt>) -> Result<(), String> {
        let saved = Saved { hunt: next };
        let bytes = serde_json::to_vec_pretty(&saved).map_err(|error| error.to_string())?;
        self.paper.save(&bytes).map_err(|error| error.to_string())?;
        self.now = saved.hunt;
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

    fn answered(self, still_bad: bool, there: impl Fn(&str) -> bool) -> Verdict {
        let first = self.paused.len() == self.suspects.len();
        if first && still_bad {
            return Verdict::NoPlugin;
        }
        let mut left: Vec<String> = self
            .suspects
            .into_iter()
            .filter(|id| first || self.paused.contains(id) != still_bad)
            .filter(|id| there(id))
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
    async fn pause_only(self: &Arc<Self>, paused: &[String]) -> Result<(), String> {
        let (stop, resume) = {
            let mut book = lock(&self.book);
            let mut next: BTreeSet<String> = paused.iter().cloned().collect();
            if *lock(&self.started) != Which::All {
                next.extend(book.roster.paused.iter().cloned());
            }
            let before = std::mem::replace(&mut book.roster.paused, next);
            let now = &book.roster.paused;
            let stop: Vec<Arc<str>> = now
                .difference(&before)
                .map(|id| id.as_str().into())
                .collect();
            let resume: Vec<Arc<str>> = before
                .difference(now)
                .filter(|id| book.roster.enabled(id))
                .map(|id| id.as_str().into())
                .collect();
            (stop, resume)
        };
        for id in stop {
            let Some(unit) = self.unit(&id) else { continue };
            let _one_at_a_time = unit.gate.lock_owned().await;
            self.ask_unit(&id, |done| Msg::Off {
                why: Some(Why::Paused),
                done,
            })
            .await??;
        }
        for id in resume {
            let Some(unit) = self.unit(&id) else { continue };
            let _one_at_a_time = unit.gate.lock_owned().await;
            let off = matches!(self.status(&id), Some(Status::Off { .. }));
            if off && lock(&self.book).roster.enabled(&id) {
                self.wake(&id);
            }
        }
        self.holder_changed();
        self.tell(News::Plugins);
        Ok(())
    }

    async fn answer_hunt(self: &Arc<Self>, still_bad: bool) -> Result<Verdict, String> {
        let _one_at_a_time = self.hunting.lock().await;
        let verdict = {
            let mut book = lock(&self.book);
            let hunt = book
                .hunting
                .now()
                .cloned()
                .ok_or("nothing is being searched")?;
            let verdict = hunt.answered(still_bad, |id| book.roster.plugins.contains_key(id));
            if let Verdict::Found(id) = &verdict {
                let detail = "it was found while searching for the plugin that makes trouble";
                let written = book.roster.change(|roster| {
                    let detail = detail.into();
                    roster.turn_off(id, Why::Faults { detail });
                });
                written.map_err(|error| error.to_string())?;
            }
            book.hunting.set(match &verdict {
                Verdict::Again(next) => Some(next.clone()),
                _ => None,
            })?;
            verdict
        };
        match &verdict {
            Verdict::Again(next) => self.pause_only(&next.paused).await?,
            Verdict::NoPlugin => self.pause_only(&[]).await?,
            Verdict::Found(id) => {
                let id: Arc<str> = id.as_str().into();
                let why = lock(&self.book)
                    .roster
                    .plugins
                    .get(&*id)
                    .and_then(|entry| entry.off.clone());
                self.ask_unit(&id, |done| Msg::Off { why, done }).await??;
                self.pause_only(&[]).await?;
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
            let hunt = {
                let mut book = lock(&shared.book);
                let on = book.roster.plugins.iter();
                let suspects: Vec<String> = on
                    .filter(|(_, entry)| entry.off.is_none() && crate::supports_runtime(entry.runtime))
                    .map(|(id, _)| id.clone())
                    .collect();
                if suspects.is_empty() {
                    return Err("no plugin is on".into());
                }
                let hunt = Hunt::begin(suspects);
                book.hunting.set(Some(hunt.clone()))?;
                hunt
            };
            shared.pause_only(&hunt.paused).await?;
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
            lock(&shared.book).hunting.set(None)?;
            shared.pause_only(&[]).await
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
            match hunt.answered(still, |_| true) {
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
