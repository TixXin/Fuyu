mod host;
#[cfg(not(windows))]
mod mac;
mod process;
#[cfg(windows)]
mod win;

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU32, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};

use app_kernel::{BATCH_LIMIT, Crowded, Hears, Launch, Refusal, Running};
use serde::Serialize;
use tokio::sync::oneshot;

use crate::{
    frame::{Frame, TURN},
    lane::Note,
    leftover::{Alive, Leftovers, SLOW, wait_over},
    lock,
};

const PROBATION: Duration = Duration::from_secs(600);
const RESTART_LIMIT: usize = 4;

type Provider = Arc<dyn Fn() -> Option<PathBuf> + Send + Sync>;
pub(crate) type Verify = Arc<dyn Fn(&Path) -> Result<(String, u32), String> + Send + Sync>;
type Group = Option<Arc<str>>;

#[derive(Serialize)]
struct Load {
    code: PathBuf,
    data: PathBuf,
    memory_mb: u32,
}

#[derive(Clone, Debug)]
pub struct NodeUsage {
    pub pid: u32,
    pub version: String,
    pub rss_bytes: u64,
    pub heaps: HashMap<Arc<str>, u64>,
}

pub(crate) struct Host {
    usage: Mutex<Option<NodeUsage>>,
    events: mpsc::Sender<Event>,
    done: (Mutex<bool>, Condvar),
}

impl Host {
    pub(super) fn mark_done(&self) {
        *lock(&self.done.0) = true;
        self.done.1.notify_all();
    }

    fn wait_done(&self, by: Instant) {
        let mut done = lock(&self.done.0);
        while !*done {
            let Some(room) = by.checked_duration_since(Instant::now()) else {
                break;
            };
            let (guard, timeout) = self
                .done
                .1
                .wait_timeout(done, room)
                .unwrap_or_else(PoisonError::into_inner);
            done = guard;
            if timeout.timed_out() {
                break;
            }
        }
    }
}

struct Slot {
    host: Arc<Host>,
    program: PathBuf,
    count: usize,
}

#[derive(Default)]
struct Registry {
    hosts: HashMap<Group, Slot>,
    isolated: HashMap<Arc<str>, Instant>,
    losses: HashMap<Group, Vec<Instant>>,
    closed: bool,
}

pub(crate) struct Manager {
    provider: Mutex<(Provider, Option<Verify>)>,
    registry: Mutex<Registry>,
    next: AtomicU32,
    pub(crate) leftovers: Leftovers<Host>,
    note: Note,
}

struct Request {
    plugin: Arc<str>,
    memory_mb: u32,
    hears: Arc<dyn Hears>,
    stopped: Arc<AtomicBool>,
    ready: oneshot::Sender<Result<(), Refusal>>,
    load: Vec<u8>,
    alive: Alive,
}

enum Event {
    Load(u32, Request),
    Turn(Frame),
    TooLarge(u32),
    Stop(u32),
    Consumed(u32, u32),
    Up(Frame),
    Lost,
    Close,
}

struct Instance {
    manager: Arc<Manager>,
    host: Arc<Host>,
    copy: u32,
    stopped: Arc<AtomicBool>,
    gone: tokio::sync::watch::Receiver<()>,
}

impl Running for Instance {
    fn turn(&self, messages: u32, batch: Vec<u8>) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        let event = if batch.len() > BATCH_LIMIT {
            Event::TooLarge(self.copy)
        } else {
            let mut bytes = Vec::with_capacity(batch.len() + 4);
            bytes.extend_from_slice(&messages.to_le_bytes());
            bytes.extend_from_slice(&batch);
            Event::Turn(Frame::new(TURN, self.copy, bytes))
        };
        drop(self.host.events.send(event));
    }

    fn stop(&self) {
        if !self.stopped.swap(true, Ordering::AcqRel) {
            self.manager.leftovers.leaving(self.copy);
            drop(self.host.events.send(Event::Stop(self.copy)));
        }
    }

    fn stopped(&self) -> std::pin::Pin<Box<dyn std::future::Future<Output = ()> + Send + '_>> {
        Box::pin(wait_over(self.gone.clone()))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        self.stop();
    }
}

fn development_node() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os("FUYU_NODE_PATH").map(PathBuf::from)
    } else {
        None
    }
}

fn location(data: &Path, plugin: &str) -> PathBuf {
    let suffix = Path::new("data").join(plugin);
    if data.ends_with(&suffix)
        && let Some(home) = data.ancestors().nth(suffix.components().count())
    {
        return home.join("runtime");
    }
    data.join(".fuyu-host")
}

impl Manager {
    pub(crate) fn new(note: Note) -> Arc<Self> {
        Arc::new(Self {
            provider: Mutex::new((Arc::new(development_node), None)),
            registry: Mutex::default(),
            next: AtomicU32::new(1),
            leftovers: Leftovers::new(SLOW),
            note,
        })
    }

    pub(crate) fn set_provider(&self, provider: Provider, verify: Option<Verify>) {
        *lock(&self.provider) = (provider, verify);
    }

    pub(crate) fn program(&self) -> Option<PathBuf> {
        let provider = Arc::clone(&lock(&self.provider).0);
        provider().filter(|path| path.is_absolute() && process::executable(path))
    }

    pub(crate) fn shutdown(&self, permanently: bool) {
        let hosts: Vec<Arc<Host>> = {
            let mut registry = lock(&self.registry);
            registry.closed |= permanently;
            registry
                .hosts
                .values()
                .map(|slot| {
                    let event = if permanently { Event::Close } else { Event::Lost };
                    drop(slot.host.events.send(event));
                    Arc::clone(&slot.host)
                })
                .collect()
        };
        if permanently {
            let by = Instant::now() + Duration::from_secs(3);
            for host in hosts {
                host.wait_done(by);
            }
        }
    }

    pub(crate) fn usage(&self) -> Vec<NodeUsage> {
        lock(&self.registry).hosts.values()
            .filter_map(|slot| lock(&slot.host.usage).clone())
            .collect()
    }

    pub(crate) async fn launch(
        self: &Arc<Self>,
        launch: Launch,
        hears: Arc<dyn Hears>,
    ) -> Result<Arc<dyn Running>, Refusal> {
        let program = self.program().ok_or(Refusal::MissingRuntime)?;
        let plugin = launch.plugin;
        let data = std::path::absolute(launch.data).map_err(failed)?;
        let code = std::path::absolute(launch.code).map_err(failed)?;
        let root = location(&data, &plugin);
        let memory_mb = launch.memory_mb;
        let load = serde_json::to_vec(&Load { code, data, memory_mb })
            .map_err(failed)?;
        let (ready, result) = oneshot::channel();
        let copy = self.next.fetch_add(1, Ordering::Relaxed);
        let stopped = Arc::new(AtomicBool::new(false));
        let (host, gone) = {
            let mut registry = lock(&self.registry);
            if let Some(done) = self.leftovers.pending(&plugin) {
                return Err(Refusal::Later { why: Crowded::SamePlugin, room: done });
            }
            let slot = self.reserve(&mut registry, &plugin, program, root)?;
            let host = Arc::clone(&slot.host);
            let alive = self.leftovers.born(&plugin, copy, &host);
            let gone = alive.until_gone();
            let request = Request {
                plugin,
                memory_mb,
                hears,
                stopped: Arc::clone(&stopped),
                ready,
                load,
                alive,
            };
            host.events.send(Event::Load(copy, request)).map_err(failed)?;
            slot.count += 1;
            (host, gone)
        };
        let instance = Arc::new(Instance { manager: Arc::clone(self), host, copy, stopped, gone });
        result.await.map_err(|_| Refusal::Failed("Node stopped during startup".into()))??;
        Ok(instance)
    }

    fn select_group(registry: &mut Registry, plugin: &Arc<str>) -> Result<Group, Refusal> {
        registry.isolated.retain(|_, at| at.elapsed() < PROBATION);
        registry.losses.retain(|_, times| {
            times.retain(|at| at.elapsed() < PROBATION);
            !times.is_empty()
        });
        let shared_unstable = registry
            .losses
            .get(&None)
            .is_some_and(|times| times.len() >= RESTART_LIMIT);
        let group = (shared_unstable || registry.isolated.contains_key(plugin))
            .then(|| Arc::clone(plugin));
        if group.is_some()
            && registry
                .losses
                .get(&group)
                .is_some_and(|times| times.len() >= RESTART_LIMIT)
        {
            return Err(Refusal::Suspended(
                "Node 多次退出，已暂停。请稍后重新启用 / Node stopped repeatedly. Enable again later."
                    .into(),
            ));
        }
        Ok(group)
    }

    fn reserve<'a>(
        self: &Arc<Self>,
        registry: &'a mut Registry,
        plugin: &Arc<str>,
        program: PathBuf,
        root: PathBuf,
    ) -> Result<&'a mut Slot, Refusal> {
        if registry.closed {
            return Err(Refusal::Failed("Fuyu is closing".into()));
        }
        let group = Self::select_group(registry, plugin)?;
        let entry = registry.hosts.entry(group.clone());
        match entry {
            std::collections::hash_map::Entry::Occupied(slot) => {
                if slot.get().program != program {
                    return Err(Refusal::Failed("请先停止旧版 Node / Stop the previous Node first".into()));
                }
                Ok(slot.into_mut())
            }
            std::collections::hash_map::Entry::Vacant(slot) => {
                let (events, queue) = mpsc::channel();
                let host = Arc::new(Host {
                    events,
                    usage: Mutex::default(),
                    done: (Mutex::new(false), Condvar::new()),
                });
                let manager = Arc::clone(self);
                let own = Arc::clone(&host);
                let path = program.clone();
                std::thread::Builder::new()
                    .name("node-host".into())
                    .spawn(move || host::run(manager, own, group, path, root, queue))
                    .map_err(failed)?;
                Ok(slot.insert(Slot { host, program, count: 0 }))
            }
        }
    }

    fn released(&self, group: &Group) -> bool {
        let mut registry = lock(&self.registry);
        let Some(slot) = registry.hosts.get_mut(group) else { return true };
        slot.count -= 1;
        if slot.count > 0 {
            return false;
        }
        registry.hosts.remove(group);
        true
    }

    fn lost(&self, group: &Group, mut suspects: Vec<Arc<str>>, affected: impl Iterator<Item = Arc<str>>) {
        let mut registry = lock(&self.registry);
        registry.hosts.remove(group);
        if !registry.closed {
            let now = Instant::now();
            let losses = registry.losses.entry(group.clone()).or_default();
            losses.push(now);
            if group.is_none() {
                if suspects.is_empty() && losses.len() > 1 {
                    suspects.extend(affected);
                }
                registry.isolated.extend(suspects.into_iter().map(|id| (id, now)));
            }
        }
    }
}

fn failed(error: impl std::fmt::Display) -> Refusal {
    Refusal::Failed(format!("Node 启动失败 / Node startup failed: {error}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shared_host_losses_isolate_fresh_plugins_instead_of_suspending_them() {
        let manager = Manager::new(Arc::new(|_| {}));
        let fresh: Arc<str> = "@t/fresh".into();
        let bad: Arc<str> = "@t/bad".into();
        for _ in 0..RESTART_LIMIT {
            manager.lost(&None, Vec::new(), std::iter::empty());
        }
        {
            let mut registry = lock(&manager.registry);
            let group = Manager::select_group(&mut registry, &fresh);
            assert!(matches!(group, Ok(Some(id)) if id == fresh));
        }
        let isolated = Some(Arc::clone(&bad));
        for _ in 0..RESTART_LIMIT {
            manager.lost(&isolated, Vec::new(), std::iter::empty());
        }
        let mut registry = lock(&manager.registry);
        assert!(matches!(
            Manager::select_group(&mut registry, &bad),
            Err(Refusal::Suspended(_))
        ));
    }
}
