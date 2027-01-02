use std::{
    collections::HashMap,
    sync::{Arc, Mutex, Weak},
    time::{Duration, Instant},
};

use tokio::sync::watch;

use crate::{GRACE, lock};

pub const EACH: usize = 1;
pub const TOTAL: usize = 8;
pub const SLOW: Duration = Duration::from_secs(3);
const HANDOVER: Duration = Duration::from_millis(500);
const LOOK_AGAIN: Duration = Duration::from_millis(100);

pub struct Leftovers<P> {
    slow: Duration,
    copies: Mutex<HashMap<u32, Trace<P>>>,
}

struct Trace<P> {
    plugin: Arc<str>,
    process: Weak<P>,
    gone: watch::Receiver<()>,
    leaving: Option<Instant>,
}

pub struct Alive {
    tell: watch::Sender<()>,
}

impl Alive {
    pub fn until_gone(&self) -> watch::Receiver<()> {
        self.tell.subscribe()
    }
}

pub struct Crowd<P> {
    pub process: Arc<P>,
    pub plugins: Vec<Arc<str>>,
}

pub struct Pending<P> {
    pub done: fuyu_api::BoxFuture<'static, ()>,
    pub leaving: Option<Weak<P>>,
}

pub(crate) async fn wait_over(mut gone: watch::Receiver<()>) {
    while gone.changed().await.is_ok() {}
}

impl<P> Trace<P> {
    fn over(&self) -> bool {
        self.gone.has_changed().is_err()
    }
}

impl<P> Leftovers<P> {
    pub fn new(slow: Duration) -> Self {
        Self {
            slow,
            copies: Mutex::default(),
        }
    }

    pub fn born(&self, plugin: &Arc<str>, copy: u32, process: &Arc<P>) -> Alive {
        let (tell, gone) = watch::channel(());
        let trace = Trace {
            plugin: Arc::clone(plugin),
            process: Arc::downgrade(process),
            gone,
            leaving: None,
        };
        lock(&self.copies).insert(copy, trace);
        Alive { tell }
    }

    pub fn leaving(&self, copy: u32) {
        if let Some(trace) = lock(&self.copies).get_mut(&copy) {
            trace.leaving = Some(Instant::now());
        }
    }

    pub fn count(&self) -> usize {
        let mut copies = lock(&self.copies);
        copies.retain(|_, trace| !trace.over());
        let leaving = copies.values().filter(|trace| trace.leaving.is_some());
        leaving.count()
    }

    fn of(&self, plugin: &str) -> Vec<watch::Receiver<()>> {
        let mut copies = lock(&self.copies);
        copies.retain(|_, trace| !trace.over());
        let mut leaving: Vec<(Instant, watch::Receiver<()>)> = copies
            .values()
            .filter(|trace| *trace.plugin == *plugin)
            .filter_map(|trace| Some((trace.leaving?, trace.gone.clone())))
            .collect();
        leaving.sort_unstable_by_key(|(at, _)| *at);
        leaving.into_iter().map(|(_, gone)| gone).collect()
    }

    pub fn crowds(&self) -> Vec<Crowd<P>> {
        let mut copies = lock(&self.copies);
        copies.retain(|_, trace| !trace.over());
        let stuck: Vec<_> = copies
            .values()
            .filter(|trace| trace.leaving.is_some_and(|at| at.elapsed() >= self.slow))
            .filter_map(|trace| Some((&trace.plugin, trace.process.upgrade()?)))
            .collect();
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for (plugin, _) in &stuck {
            *counts.entry(plugin).or_default() += 1;
        }
        let mut processes: Vec<Crowd<P>> = Vec::new();
        for (plugin, process) in &stuck {
            let known = processes
                .iter_mut()
                .find(|crowd| Arc::ptr_eq(&crowd.process, process));
            match known {
                Some(crowd) => crowd.plugins.push(Arc::clone(plugin)),
                None => processes.push(Crowd {
                    process: Arc::clone(process),
                    plugins: vec![Arc::clone(plugin)],
                }),
            }
        }
        processes.sort_by_key(|crowd| std::cmp::Reverse(crowd.plugins.len()));
        let mut left = stuck.len();
        processes.retain(|crowd| {
            let doubled = crowd
                .plugins
                .iter()
                .any(|plugin| counts.get(&**plugin).copied().unwrap_or(0) > EACH);
            let full = left > TOTAL;
            if doubled || full {
                left -= crowd.plugins.len();
                for plugin in &crowd.plugins {
                    if let Some(count) = counts.get_mut(&**plugin) {
                        *count -= 1;
                    }
                }
            }
            doubled || full
        });
        processes
    }

    pub fn pending(&self, plugin: &str) -> Option<fuyu_api::BoxFuture<'static, ()>> {
        self.pending_process(plugin).map(|pending| pending.done)
    }

    pub fn pending_process(&self, plugin: &str) -> Option<Pending<P>> {
        let mut copies = lock(&self.copies);
        copies.retain(|_, trace| !trace.over());
        let trace = copies.values().find(|trace| *trace.plugin == *plugin)?;
        Some(Pending {
            done: Box::pin(wait_over(trace.gone.clone())),
            leaving: trace.leaving.is_some().then(|| trace.process.clone()),
        })
    }

    pub async fn room_for(&self, plugin: &str, clear: impl Fn()) {
        if let Some(last) = self.of(plugin).pop() {
            drop(tokio::time::timeout(GRACE + HANDOVER, wait_over(last)).await);
        }
        while self.of(plugin).len() > EACH {
            clear();
            tokio::time::sleep(LOOK_AGAIN).await;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Process;

    struct Stage {
        leftovers: Leftovers<Process>,
        held: Vec<Alive>,
    }

    impl Stage {
        fn new(slow: Duration) -> Self {
            Self {
                leftovers: Leftovers::new(slow),
                held: Vec::new(),
            }
        }

        fn stuck(&mut self, plugin: &str, process: &Arc<Process>) {
            let copy = self.held.len() as u32;
            let alive = self.leftovers.born(&plugin.into(), copy, process);
            self.leftovers.leaving(copy);
            self.held.push(alive);
        }

        fn crowds(&self) -> Vec<usize> {
            let crowds = self.leftovers.crowds();
            crowds.iter().map(|crowd| crowd.plugins.len()).collect()
        }
    }

    #[tokio::test(start_paused = true)]
    async fn one_stuck_copy_may_stay_and_the_second_ends_the_process() {
        let (one, two) = (Arc::new(Process), Arc::new(Process));
        let mut stage = Stage::new(Duration::ZERO);
        stage.stuck("@a/one", &one);
        stage.stuck("@a/two", &two);
        assert!(stage.crowds().is_empty());
        let began = tokio::time::Instant::now();
        stage.leftovers.room_for("@a/one", || unreachable!()).await;
        assert!(began.elapsed() < Duration::from_secs(2));
        stage.stuck("@a/one", &one);
        let crowds = stage.leftovers.crowds();
        assert!(crowds.len() == 1 && Arc::ptr_eq(&crowds[0].process, &one));
        let held = Mutex::new(std::mem::take(&mut stage.held));
        let clear = || lock(&held).clear();
        stage.leftovers.room_for("@a/one", clear).await;
        assert_eq!(stage.leftovers.count(), 0);
    }

    #[test]
    fn stopping_forty_at_once_after_seven_ends_the_fullest_process() {
        let (one, two) = (Arc::new(Process), Arc::new(Process));
        let mut stage = Stage::new(Duration::ZERO);
        for number in 0..7 {
            stage.stuck(&format!("@a/{number}"), &one);
        }
        assert!(stage.crowds().is_empty());
        for number in 0..40 {
            stage.stuck(&format!("@b/{number}"), &two);
        }
        assert_eq!(stage.crowds(), [40]);
        stage.held.truncate(7);
        assert!(stage.crowds().is_empty());
        for number in 0..4 {
            stage.stuck(&format!("@c/{number}"), &Arc::clone(&two));
        }
        assert_eq!(stage.crowds(), [7]);
    }

    #[test]
    fn running_copies_and_those_just_stopped_do_not_count() {
        let process = Arc::new(Process);
        let mut stage = Stage::new(SLOW);
        for number in 0..40 {
            stage.stuck(&format!("@a/{number}"), &process);
        }
        assert!(stage.crowds().is_empty());
        assert_eq!(stage.leftovers.count(), 40);
        let leftovers = Leftovers::new(Duration::ZERO);
        let _running = leftovers.born(&"@a/one".into(), 1, &process);
        assert_eq!(leftovers.count(), 0);
    }

    #[tokio::test(start_paused = true)]
    async fn running_copies_never_stall_new_ones_and_only_needed_processes_end() {
        let (one, two) = (Arc::new(Process), Arc::new(Process));
        let fresh = Leftovers::new(Duration::ZERO);
        let _live = fresh.born(&"@a/live".into(), 1, &one);
        let began = tokio::time::Instant::now();
        fresh.room_for("@a/live", || unreachable!()).await;
        assert_eq!(began.elapsed(), Duration::ZERO);

        let mut stage = Stage::new(Duration::ZERO);
        stage.stuck("@a/one", &one);
        let _active = stage.leftovers.born(&"@a/one".into(), 99, &one);
        tokio::time::timeout(
            Duration::from_secs(5),
            stage.leftovers.room_for("@a/one", || {}),
        )
        .await
        .expect("a running copy must not trap room_for in an endless loop");

        stage.stuck("@a/one", &two);
        assert_eq!(stage.leftovers.crowds().len(), 1);
    }
}
