use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
    time::Duration,
};

use app_kernel::{Crowded, Refusal};
use tokio::sync::watch;

use crate::{GRACE, lock};

pub const EACH: usize = 1;
pub const TOTAL: usize = 8;
const HANDOVER: Duration = Duration::from_millis(500);

pub struct Leftovers {
    each: usize,
    total: usize,
    copies: Mutex<HashMap<Arc<str>, Vec<Trace>>>,
    ended: watch::Sender<u64>,
}

struct Trace {
    gone: watch::Receiver<()>,
    leaving: bool,
    copy: u32,
}

pub struct Alive {
    _tell: watch::Sender<()>,
    ended: watch::Sender<u64>,
}

impl Drop for Alive {
    fn drop(&mut self) {
        let ended = self.ended.clone();
        ended.send_modify(|count| *count += 1);
    }
}

fn over(gone: &watch::Receiver<()>) -> bool {
    gone.has_changed().is_err()
}

async fn wait_over(mut gone: watch::Receiver<()>) {
    while gone.changed().await.is_ok() {}
}

impl Leftovers {
    pub fn new(each: usize, total: usize) -> Self {
        Self {
            each,
            total,
            copies: Mutex::default(),
            ended: watch::Sender::new(0),
        }
    }

    pub fn born(&self, plugin: &Arc<str>, copy: u32) -> Alive {
        let (tell, gone) = watch::channel(());
        let trace = Trace {
            gone,
            leaving: false,
            copy,
        };
        lock(&self.copies)
            .entry(Arc::clone(plugin))
            .or_default()
            .push(trace);
        Alive {
            _tell: tell,
            ended: self.ended.clone(),
        }
    }

    pub fn leaving(&self, plugin: &str, copy: u32) {
        if let Some(traces) = lock(&self.copies).get_mut(plugin) {
            for trace in traces.iter_mut().filter(|trace| trace.copy == copy) {
                trace.leaving = true;
            }
        }
    }

    fn of(&self, plugin: &str) -> Vec<watch::Receiver<()>> {
        let mut copies = lock(&self.copies);
        copies.retain(|_, traces| {
            traces.retain(|trace| !over(&trace.gone));
            !traces.is_empty()
        });
        copies
            .get(plugin)
            .map(|traces| traces.iter().map(|trace| trace.gone.clone()).collect())
            .unwrap_or_default()
    }

    pub fn count(&self) -> usize {
        lock(&self.copies)
            .values()
            .flatten()
            .filter(|trace| trace.leaving && !over(&trace.gone))
            .count()
    }

    pub async fn room_for(&self, plugin: &Arc<str>) -> Result<(), Refusal> {
        let mut any = self.ended.subscribe();
        if let Some(last) = self.of(plugin).pop() {
            drop(tokio::time::timeout(GRACE + HANDOVER, wait_over(last)).await);
        }
        let mut before = self.of(plugin);
        if before.len() > self.each {
            let oldest = before.swap_remove(0);
            let room = Box::pin(wait_over(oldest));
            return Err(Refusal::Later {
                why: Crowded::SamePlugin,
                room,
            });
        }
        if self.count() >= self.total {
            let room = Box::pin(async move { drop(any.changed().await) });
            return Err(Refusal::Later {
                why: Crowded::AllPlugins,
                room,
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stuck(leftovers: &Leftovers, plugin: &Arc<str>, copy: u32) -> Alive {
        let alive = leftovers.born(plugin, copy);
        leftovers.leaving(plugin, copy);
        alive
    }

    fn why(outcome: &Result<(), Refusal>) -> Option<Crowded> {
        match outcome {
            Err(Refusal::Later { why, .. }) => Some(*why),
            _ => None,
        }
    }

    #[tokio::test(start_paused = true)]
    async fn one_stuck_copy_is_left_behind_and_a_second_one_blocks() {
        let leftovers = Leftovers::new(EACH, TOTAL);
        let plugin: Arc<str> = "@a/one".into();
        assert!(leftovers.room_for(&plugin).await.is_ok());
        let first = stuck(&leftovers, &plugin, 1);
        assert!(leftovers.room_for(&plugin).await.is_ok());
        let _second = stuck(&leftovers, &plugin, 2);
        let refused = leftovers.room_for(&plugin).await;
        assert_eq!(why(&refused), Some(Crowded::SamePlugin));
        assert!(leftovers.room_for(&"@a/two".into()).await.is_ok());
        let Err(Refusal::Later { room, .. }) = refused else {
            panic!("was let in")
        };
        drop(first);
        room.await;
        assert!(leftovers.room_for(&plugin).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn eight_stuck_copies_block_every_plugin_until_one_comes_back() {
        let leftovers = Leftovers::new(EACH, TOTAL);
        let mut held: Vec<Alive> = (0..TOTAL as u32)
            .map(|copy| stuck(&leftovers, &format!("@a/{copy}").into(), copy))
            .collect();
        let newcomer: Arc<str> = "@b/new".into();
        let refused = leftovers.room_for(&newcomer).await;
        assert_eq!(why(&refused), Some(Crowded::AllPlugins));
        held.pop();
        assert!(leftovers.room_for(&newcomer).await.is_ok());
    }

    #[tokio::test(start_paused = true)]
    async fn running_copies_do_not_count_as_left_behind() {
        let leftovers = Leftovers::new(EACH, 1);
        let _running = leftovers.born(&"@a/one".into(), 1);
        assert_eq!(leftovers.count(), 0);
        assert!(leftovers.room_for(&"@a/two".into()).await.is_ok());
    }
}
