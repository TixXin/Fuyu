use std::{
    collections::HashMap,
    ffi::OsString,
    io::Result,
    path::PathBuf,
    sync::{
        Arc, Mutex, Weak,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    time::{Duration, Instant},
};

use app_kernel::{Hears, Launch, Launching, Refusal, Runner, Running};

use crate::{
    lane::{Copy, Lane, Note},
    leftover::{EACH, Leftovers, TOTAL},
    lock,
    serve::{Hello, Load, Reopen},
};

const PROBATION: Duration = Duration::from_secs(600);
const UNUSED: Duration = Duration::from_secs(60);
const AGAIN: Duration = Duration::from_millis(50);
const PATIENT: Duration = Duration::from_secs(60);
const QUICK_TIMES: usize = 3;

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
    options: Options,
    lanes: Mutex<HashMap<Key, Arc<Lane>>>,
    alone: Mutex<HashMap<Arc<str>, Instant>>,
    leftovers: Leftovers,
    next: AtomicU32,
    guarded: AtomicBool,
    losses: Mutex<Vec<Instant>>,
    me: Weak<Shared>,
}

pub struct Sandbox(Arc<Shared>);

impl Shared {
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
        let hello = Hello {
            reopen: self.options.reopen.clone(),
        };
        let alone = matches!(key, Key::Alone(_));
        let note = Arc::clone(&self.options.note);
        let lane = Lane::open(
            &self.options.program,
            &self.options.args,
            &hello,
            alone,
            note,
            lost,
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

    fn guard_again(&self) {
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
            if let Some(shared) = me
                .upgrade()
                .filter(|shared| shared.guarded.load(Ordering::SeqCst))
                && let Err(error) = shared.lane(&Key::Official)
            {
                (shared.options.note)(format!("the plugin process does not start: {error}"));
                shared.guard_again();
            }
        };
        drop(
            std::thread::Builder::new()
                .name("sandbox-again".into())
                .spawn(again),
        );
    }
}

impl Sandbox {
    pub fn new(options: Options) -> Self {
        Self(Arc::new_cyclic(|me| Shared {
            options,
            lanes: Mutex::default(),
            alone: Mutex::default(),
            leftovers: Leftovers::new(EACH, TOTAL),
            next: AtomicU32::new(1),
            guarded: AtomicBool::new(false),
            losses: Mutex::default(),
            me: me.clone(),
        }))
    }

    pub fn stand_guard(&self) -> Result<()> {
        self.0.guarded.store(true, Ordering::SeqCst);
        self.0.lane(&Key::Official).map(drop)
    }

    pub fn close(&self) {
        self.0.guarded.store(false, Ordering::SeqCst);
        for (_, lane) in lock(&self.0.lanes).drain() {
            lane.close();
        }
    }

    pub fn kill_all(&self) {
        let lanes: Vec<Arc<Lane>> = lock(&self.0.lanes).drain().map(|(_, lane)| lane).collect();
        for lane in lanes {
            lane.kill();
        }
    }

    pub fn left_behind(&self) -> usize {
        self.0.leftovers.count()
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        self.close();
    }
}

impl Runner for Sandbox {
    fn launch(&self, launch: Launch, hears: Arc<dyn Hears>) -> Launching<'_> {
        Box::pin(async move {
            let shared = &self.0;
            shared.leftovers.room_for(&launch.plugin).await?;
            let key = shared.key(&launch);
            let lane = shared.lane(&key).map_err(|error| {
                Refusal::Failed(format!("the plugin process does not start: {error}"))
            })?;
            let copy = shared.next.fetch_add(1, Ordering::Relaxed);
            let alive = shared.leftovers.born(&launch.plugin, copy);
            let load = Load {
                code: launch.code,
                data: launch.data,
                memory_mb: launch.memory_mb,
                tape: launch.tape,
            };
            let (me, plugin) = (Arc::downgrade(shared), Arc::clone(&launch.plugin));
            let leaving = Box::new(move || {
                if let Some(shared) = me.upgrade() {
                    shared.leftovers.leaving(&plugin, copy);
                }
            });
            let running = Arc::new(Copy::new(&lane, copy, leaving));
            lane.load(copy, &launch.plugin, &load, hears, alive);
            Ok(running as Arc<dyn Running>)
        })
    }
}
