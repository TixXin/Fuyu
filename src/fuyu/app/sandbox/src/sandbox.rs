use std::{
    collections::HashMap,
    ffi::OsString,
    io::Result,
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use app_kernel::{Crowded, Hears, Launch, Launching, Refusal, Runner, Running};
use fuyu_api::PluginRuntime;

use crate::{
    dying::Dying,
    lane::{Copy, Lane, Note},
    leftover::{Leftovers, SLOW},
    lock,
    node::Manager,
    serve::{Hello, Load, Reopen},
};

const PROBATION: Duration = Duration::from_secs(600);
const UNUSED: Duration = SLOW;
const AGAIN: Duration = Duration::from_millis(50);
const PATIENT: Duration = Duration::from_secs(60);
const QUICK_TIMES: usize = 3;
const SWEEP: Duration = Duration::from_millis(100);

pub struct Options {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub reopen: Option<Reopen>,
    pub note: Note,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Key {
    Official,
    Others,
    Alone(Arc<str>),
}

struct Shared {
    nodes: Arc<Manager>,
    options: Options,
    lanes: Mutex<HashMap<Key, Arc<Lane>>>,
    alone: Mutex<HashMap<Arc<str>, Instant>>,
    leftovers: Leftovers<Lane>,
    dying: Arc<Dying>,
    stops: AtomicU64,
    sweeping: AtomicBool,
    retrying: AtomicBool,
    next: AtomicU32,
    guarded: AtomicBool,
    on_trial: AtomicBool,
    leaving: AtomicBool,
    losses: Mutex<Vec<Instant>>,
    me: Weak<Shared>,
}

pub struct Sandbox(Arc<Shared>);

impl Shared {
    fn hello(&self, key: &Key) -> Hello {
        let guards = *key == Key::Official
            && self.guarded.load(Ordering::SeqCst)
            && !self.on_trial.load(Ordering::SeqCst)
            && !self.leaving.load(Ordering::SeqCst);
        Hello {
            reopen: self.options.reopen.clone().filter(|_| guards),
        }
    }

    fn key(&self, launch: &Launch) -> Key {
        let mut alone = lock(&self.alone);
        alone.retain(|_, since| since.elapsed() < PROBATION);
        if alone.contains_key(&launch.plugin) {
            return Key::Alone(Arc::clone(&launch.plugin));
        }
        if launch.official {
            Key::Official
        } else {
            Key::Others
        }
    }

    fn lane(&self, key: &Key) -> Result<Arc<Lane>> {
        let mut lanes = lock(&self.lanes);
        lanes.retain(|other, lane| {
            let unused = *other != Key::Official && other != key && lane.unused_for(UNUSED);
            if unused {
                lane.close();
            }
            !lane.dead()
        });
        if let Some(lane) = lanes.get(key) {
            lane.touch();
            return Ok(Arc::clone(lane));
        }
        let (me, own) = (self.me.clone(), key.clone());
        let lost = Box::new(move |suspects| {
            if let Some(shared) = me.upgrade() {
                shared.lost(&own, suspects);
            }
        });
        let hello = self.hello(key);
        let alone = matches!(key, Key::Alone(_));
        let note = Arc::clone(&self.options.note);
        let lane = Lane::open(
            &self.options.program,
            &self.options.args,
            &hello,
            alone,
            note,
            lost,
            Arc::clone(&self.dying),
        )?;
        lanes.insert(key.clone(), Arc::clone(&lane));
        Ok(lane)
    }

    fn lost(&self, key: &Key, suspects: Vec<Arc<str>>) {
        if !matches!(key, Key::Alone(_)) {
            let mut alone = lock(&self.alone);
            for plugin in suspects {
                alone.insert(plugin, Instant::now());
            }
        }
        if *key == Key::Official && self.guarded.load(Ordering::SeqCst) {
            self.guard_again();
        }
    }

    fn tidy(&self) {
        for crowd in self.leftovers.crowds() {
            (self.options.note)(format!(
                "{} stopped copies do not end, so their process is started again: {}",
                crowd.plugins.len(),
                crowd.plugins.join(", ")
            ));
            lock(&self.alone).extend(crowd.plugins.into_iter().map(|id| (id, Instant::now())));
            lock(&self.lanes).retain(|_, lane| !Arc::ptr_eq(lane, &crowd.process));
            crowd.process.recycle();
        }
        if self.guarded.load(Ordering::SeqCst)
            && let Err(error) = self.lane(&Key::Official)
        {
            (self.options.note)(format!("the plugin process does not start: {error}"));
            self.guard_again();
        }
    }

    fn sweep_later(&self) {
        self.stops.fetch_add(1, Ordering::SeqCst);
        if self.sweeping.swap(true, Ordering::SeqCst) {
            return;
        }
        let me = self.me.clone();
        let sweep = move || {
            loop {
                let Some(seen) = me.upgrade().map(|own| own.stops.load(Ordering::SeqCst)) else {
                    return;
                };
                std::thread::sleep(SLOW + SWEEP);
                let Some(own) = me.upgrade() else { return };
                own.tidy();
                own.sweeping.store(false, Ordering::SeqCst);
                if own.stops.load(Ordering::SeqCst) == seen
                    || own.sweeping.swap(true, Ordering::SeqCst)
                {
                    return;
                }
            }
        };
        let started = std::thread::Builder::new()
            .name("sandbox-sweep".into())
            .spawn(sweep);
        if started.is_err() {
            self.sweeping.store(false, Ordering::SeqCst);
        }
    }

    fn guard_again(&self) {
        if self.retrying.swap(true, Ordering::SeqCst) {
            return;
        }
        let recent = {
            let mut losses = lock(&self.losses);
            losses.retain(|at| at.elapsed() < PROBATION);
            losses.push(Instant::now());
            losses.len()
        };
        let pause = if recent > QUICK_TIMES { PATIENT } else { AGAIN };
        let me = self.me.clone();
        let again = move || {
            std::thread::sleep(pause);
            let Some(shared) = me.upgrade() else { return };
            shared.retrying.store(false, Ordering::SeqCst);
            if shared.guarded.load(Ordering::SeqCst)
                && let Err(error) = shared.lane(&Key::Official)
            {
                (shared.options.note)(format!("the plugin process does not start: {error}"));
                shared.guard_again();
            }
        };
        let started = std::thread::Builder::new()
            .name("sandbox-again".into())
            .spawn(again);
        if started.is_err() {
            self.retrying.store(false, Ordering::SeqCst);
        }
    }
}

impl Sandbox {
    pub fn new(options: Options) -> Self {
        Self(Arc::new_cyclic(|me| Shared {
            nodes: Manager::new(Arc::clone(&options.note)),
            options,
            lanes: Mutex::default(),
            alone: Mutex::default(),
            leftovers: Leftovers::new(SLOW),
            dying: Arc::default(),
            stops: AtomicU64::new(0),
            sweeping: AtomicBool::new(false),
            retrying: AtomicBool::new(false),
            next: AtomicU32::new(1),
            guarded: AtomicBool::new(false),
            on_trial: AtomicBool::new(false),
            leaving: AtomicBool::new(false),
            losses: Mutex::default(),
            me: me.clone(),
        }))
    }

    pub fn set_on_trial(&self, waiting: bool) {
        let lanes = lock(&self.0.lanes);
        self.0.on_trial.store(waiting, Ordering::SeqCst);
        if let Some(lane) = lanes.get(&Key::Official) {
            lane.greet(&self.0.hello(&Key::Official));
        }
    }

    pub fn set_node_provider(&self, provider: impl Fn() -> Option<PathBuf> + Send + Sync + 'static) {
        self.0.nodes.set_provider(Arc::new(provider), None);
    }

    pub fn set_checked_node_provider(
        &self,
        provider: impl Fn() -> Option<PathBuf> + Send + Sync + 'static,
        verify: impl Fn(&std::path::Path) -> std::result::Result<(String, u32), String> + Send + Sync + 'static,
    ) {
        self.0.nodes.set_provider(Arc::new(provider), Some(Arc::new(verify)));
    }

    pub fn node_usage(&self) -> Vec<crate::NodeUsage> {
        self.0.nodes.usage()
    }

    pub fn stand_guard(&self) -> Result<()> {
        self.0.guarded.store(true, Ordering::SeqCst);
        let lane = self.0.lane(&Key::Official)?;
        lane.greet(&self.0.hello(&Key::Official));
        Ok(())
    }

    pub fn stand_down(&self) {
        self.0.guarded.store(false, Ordering::SeqCst);
        self.0.leaving.store(true, Ordering::SeqCst);
        let lanes: Vec<(Key, Arc<Lane>)> = lock(&self.0.lanes)
            .iter()
            .map(|(key, lane)| (key.clone(), Arc::clone(lane)))
            .collect();
        for (key, lane) in lanes {
            lane.greet_sync(&self.0.hello(&key), Duration::from_millis(500));
        }
    }

    pub fn close(&self) {
        self.0.guarded.store(false, Ordering::SeqCst);
        self.0.leaving.store(true, Ordering::SeqCst);
        let lanes: Vec<Arc<Lane>> = lock(&self.0.lanes).drain().map(|(_, lane)| lane).collect();
        for lane in lanes {
            lane.close();
        }
        self.0.nodes.shutdown(true);
        self.0.dying.wait_empty(Duration::from_secs(4));
    }

    pub fn kill_all(&self) {
        self.0.nodes.shutdown(false);
        let lanes: Vec<Arc<Lane>> = lock(&self.0.lanes).drain().map(|(_, lane)| lane).collect();
        for lane in lanes {
            lane.kill();
        }
    }

    pub fn left_behind(&self) -> usize {
        self.0.leftovers.count() + self.0.nodes.leftovers.count()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        self.close();
    }
}

impl Runner for Sandbox {
    fn available(&self, runtime: PluginRuntime) -> bool {
        match runtime {
            PluginRuntime::Rust => true,
            PluginRuntime::Node => self.0.nodes.program().is_some(),
        }
    }

    fn wait_stopped<'a>(&'a self, plugin: &'a str) -> fuyu_api::BoxFuture<'a, ()> {
        Box::pin(async move {
            while let Some(mut pending) = self.0.leftovers.pending_process(plugin) {
                if tokio::time::timeout(SLOW, &mut pending.done).await.is_err() {
                    if let Some(lane) = pending.leaving.and_then(|lane| lane.upgrade())
                        && !lane.dead()
                    {
                        lock(&self.0.alone).insert(plugin.into(), Instant::now());
                        (self.0.options.note)(format!(
                            "{plugin} did not exit, restarting its process"
                        ));
                        lane.recycle();
                    }
                    pending.done.await;
                }
            }
            while let Some(done) = self.0.nodes.leftovers.pending(plugin) {
                done.await;
            }
        })
    }

    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move {
            let shared = &self.0;
            if launch.runtime == PluginRuntime::Node {
                return shared.nodes.launch(launch, hears).await;
            }
            while let Some(done) = shared.nodes.leftovers.pending(&launch.plugin) {
                done.await;
            }
            let tidy = || shared.tidy();
            shared.leftovers.room_for(&launch.plugin, tidy).await;
            if shared.dying.full().await {
                let why = Crowded::AllPlugins;
                let room = Box::pin(Arc::clone(&shared.dying).room());
                return Err(Refusal::Later { why, room });
            }
            let key = shared.key(&launch);
            let lane = shared.lane(&key).map_err(|error| {
                Refusal::Failed(format!("the plugin process does not start: {error}"))
            })?;
            let copy = shared.next.fetch_add(1, Ordering::Relaxed);
            let alive = shared.leftovers.born(&launch.plugin, copy, &lane);
            let load = Load {
                code: launch.code,
                data: launch.data,
                memory_mb: launch.memory_mb,
                tape: launch.tape,
            };
            let me = Arc::downgrade(shared);
            let leaving = Box::new(move || {
                if let Some(shared) = me.upgrade() {
                    shared.leftovers.leaving(copy);
                    shared.sweep_later();
                }
            });
            let me = Arc::downgrade(shared);
            let id = Arc::clone(&launch.plugin);
            let stuck = Box::new(move || {
                if let Some(shared) = me.upgrade() {
                    lock(&shared.alone).insert(Arc::clone(&id), Instant::now());
                    (shared.options.note)(format!("{id} did not exit, restarting its process"));
                }
            });
            let running = Arc::new(Copy::new(&lane, copy, leaving, stuck, alive.until_gone()));
            lane.load(copy, &launch.plugin, &load, hears, alive);
            Ok(running as Arc<dyn Running>)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn once_it_stands_down_nobody_is_told_to_reopen_the_main_program() {
        let reopen = Reopen {
            program: "fuyu".into(),
            args: Vec::new(),
        };
        let sandbox = Sandbox::new(Options {
            program: "sandbox".into(),
            args: Vec::new(),
            reopen: Some(reopen.clone()),
            note: Arc::new(|_| {}),
        });
        sandbox.0.guarded.store(true, Ordering::SeqCst);
        assert_eq!(sandbox.0.hello(&Key::Official).reopen, Some(reopen));
        sandbox.stand_down();
        assert_eq!(sandbox.0.hello(&Key::Official).reopen, None);
    }

    fn idle(reopen: Option<Reopen>) -> Sandbox {
        let (program, args) = if cfg!(windows) {
            ("ping", vec!["-n", "60", "127.0.0.1"])
        } else {
            ("sleep", vec!["60"])
        };
        Sandbox::new(Options {
            program: program.into(),
            args: args.into_iter().map(OsString::from).collect(),
            reopen,
            note: Arc::new(|_| {}),
        })
    }

    #[test]
    fn a_process_emptied_right_after_its_start_is_closed_by_the_sweep_that_follows() {
        let sandbox = idle(None);
        sandbox.stand_guard().unwrap();
        let official = sandbox.0.lane(&Key::Official).unwrap();
        let others = sandbox.0.lane(&Key::Others).unwrap();
        sandbox.0.sweep_later();
        let began = Instant::now();
        while !others.dead() && began.elapsed() < SLOW * 4 {
            std::thread::sleep(AGAIN);
        }
        assert!(others.dead() && !official.dead());
        sandbox.stand_down();
        sandbox.kill_all();
    }

    #[test]
    fn only_the_official_process_on_guard_may_reopen_the_main_program() {
        let reopen = Reopen {
            program: "fuyu".into(),
            args: Vec::new(),
        };
        let sandbox = idle(Some(reopen.clone()));
        let keys = [Key::Official, Key::Others, Key::Alone("@a/one".into())];
        let told = || {
            keys.each_ref()
                .map(|key| sandbox.0.lane(key).unwrap().greeted())
        };
        assert_eq!(told(), [None, None, None]);
        sandbox.set_on_trial(true);
        sandbox.stand_guard().unwrap();
        assert_eq!(told(), [None, None, None]);
        sandbox.set_on_trial(false);
        assert_eq!(told(), [Some(reopen), None, None]);
        sandbox.stand_down();
        sandbox.set_on_trial(false);
        assert_eq!(told(), [None, None, None]);
        sandbox.kill_all();
    }

    #[test]
    fn repeated_tidy_while_the_guard_cannot_start_schedules_only_one_retry() {
        let sandbox = Sandbox::new(Options {
            program: "no-such-program".into(),
            args: Vec::new(),
            reopen: None,
            note: Arc::new(|_| {}),
        });
        assert!(sandbox.stand_guard().is_err());
        lock(&sandbox.0.losses).extend([Instant::now(); QUICK_TIMES]);
        for _ in 0..5 {
            sandbox.0.tidy();
        }
        assert_eq!(lock(&sandbox.0.losses).len(), QUICK_TIMES + 1);
        sandbox.close();
    }
}
