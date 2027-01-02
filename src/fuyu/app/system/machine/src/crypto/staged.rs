use std::{collections::BTreeMap, sync::PoisonError};

use app_system_base::{Error, contract::Failure};
use fuyu_system_base::Bytes;
use fuyu_system_machine::crypto::{MAX_SEALED, PIECE, Stage};
use zeroize::Zeroizing;

use super::{Crypto, Done, stopped};

const MAX_JOBS: usize = 4;
const MAX_WAITING: usize = 2 * MAX_SEALED;

#[derive(Default)]
pub(super) struct Jobs {
    jobs: BTreeMap<u64, Job>,
    last: u64,
}

struct Job {
    plugin: String,
    data: Zeroizing<Vec<u8>>,
    taken: usize,
}

impl Jobs {
    fn of(&self, plugin: &str, job: u64) -> Done<&Job> {
        self.jobs
            .get(&job)
            .filter(|found| found.plugin == plugin)
            .ok_or_else(|| Failure::new("gone", "nothing is waiting under that number"))
    }

    pub(super) fn held(&self, plugin: &str) -> usize {
        self.jobs
            .values()
            .filter(|job| job.plugin == plugin)
            .map(|job| job.data.len())
            .sum()
    }

    fn start(&mut self, plugin: &str, data: Zeroizing<Vec<u8>>) -> Done<u64> {
        let count = self.jobs.values().filter(|job| job.plugin == plugin).count();
        if count >= MAX_JOBS || self.held(plugin) + data.len() > MAX_WAITING {
            return Err(Error::busy("too much is waiting already").into());
        }
        self.last += 1;
        let job = Job { plugin: plugin.to_owned(), data, taken: 0 };
        self.jobs.insert(self.last, job);
        Ok(self.last)
    }

    pub(super) fn drop_of(&mut self, plugin: &str) {
        self.jobs.retain(|_, job| job.plugin != plugin);
    }
}

fn too_long() -> Failure {
    Error::invalid("too much data at once").into()
}

impl Crypto {
    pub(super) fn jobs(&self) -> std::sync::MutexGuard<'_, Jobs> {
        self.inner.jobs.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn stage(&self, plugin: &str, run: u64, stage: Stage) -> Done<u64> {
        let mut jobs = self.jobs();
        if self.run(plugin) != run {
            return Err(stopped().into());
        }
        let Stage { job, data, .. } = stage;
        if job == 0 {
            return jobs.start(plugin, Zeroizing::new(data.0));
        }
        let waiting = jobs.of(plugin, job)?.data.len();
        if waiting + data.0.len() > MAX_SEALED {
            jobs.jobs.remove(&job);
            return Err(too_long());
        }
        if jobs.held(plugin) + data.0.len() > MAX_WAITING {
            return Err(Error::busy("too much is waiting already").into());
        }
        if let Some(found) = jobs.jobs.get_mut(&job) {
            found.data.extend_from_slice(&data.0);
        }
        Ok(job)
    }

    pub(super) fn whole(&self, plugin: &str, job: u64, last: Vec<u8>) -> Done<Vec<u8>> {
        let mut all = if job == 0 {
            last
        } else {
            let mut jobs = self.jobs();
            jobs.of(plugin, job)?;
            let mut waiting = jobs
                .jobs
                .remove(&job)
                .map(|mut job| std::mem::take(&mut *job.data))
                .unwrap_or_default();
            waiting.extend_from_slice(&last);
            waiting
        };
        if all.len() > MAX_SEALED {
            return Err(too_long());
        }
        all.shrink_to_fit();
        Ok(all)
    }

    pub(super) fn first_piece(
        &self,
        plugin: &str,
        run: u64,
        mut all: Zeroizing<Vec<u8>>,
    ) -> Done<(Bytes, u64, u64)> {
        if all.len() <= PIECE {
            if self.run(plugin) != run {
                return Err(stopped().into());
            }
            return Ok((Bytes(std::mem::take(&mut *all)), 0, 0));
        }
        let rest = Zeroizing::new(all.split_off(PIECE));
        let left = rest.len() as u64;
        let mut jobs = self.jobs();
        if self.run(plugin) != run {
            return Err(stopped().into());
        }
        let job = jobs.start(plugin, rest)?;
        Ok((Bytes(std::mem::take(&mut *all)), job, left))
    }

    pub(crate) fn fetch(&self, plugin: &str, job: u64) -> Done<Bytes> {
        let mut jobs = self.jobs();
        jobs.of(plugin, job)?;
        let Some(found) = jobs.jobs.get_mut(&job) else {
            return Ok(Bytes(Vec::new()));
        };
        let from = found.taken;
        let to = found.data.len().min(from + PIECE);
        let piece = found.data[from..to].to_vec();
        found.taken = to;
        if to == found.data.len() {
            jobs.jobs.remove(&job);
        }
        Ok(Bytes(piece))
    }
}
