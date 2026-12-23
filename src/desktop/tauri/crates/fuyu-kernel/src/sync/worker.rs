use std::{
    sync::{atomic::Ordering, Arc, MutexGuard, PoisonError},
    thread,
    time::{Duration, Instant},
};

use super::{
    config::{self, SyncBackendKind},
    engine::{guard, SyncService},
    lan::runtime::Wake as LanWake,
    stored_file::LoadError,
};

const PUSH_DELAY: Duration = Duration::from_secs(5);
const PULL_EVERY: Duration = Duration::from_secs(5 * 60);
const STARTUP_PAUSE: Duration = Duration::from_secs(2);
const STARTUP_WAIT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Wake {
    Changed,
    Now,
}

#[derive(Default)]
pub(super) struct WorkerState {
    pub(super) allowed: bool,
    pub(super) desired: bool,
    pub(super) running: bool,
    pub(super) generation: u64,
    pub(super) pending: Option<Wake>,
}

fn merge_wake(current: Option<Wake>, next: Wake) -> Wake {
    match (current, next) {
        (Some(Wake::Now), _) | (_, Wake::Now) => Wake::Now,
        _ => Wake::Changed,
    }
}

struct WorkerGuard {
    service: Arc<SyncService>,
    generation: u64,
    armed: bool,
}

impl WorkerGuard {
    fn new(service: &Arc<SyncService>, generation: u64) -> Self {
        Self { service: Arc::clone(service), generation, armed: true }
    }

    fn disarm(&mut self) {
        self.armed = false;
    }
}

impl Drop for WorkerGuard {
    fn drop(&mut self) {
        if !self.armed {
            return;
        }
        let mut worker = guard(&self.service.worker);
        if worker.generation == self.generation {
            worker.running = false;
            self.service.worker_active.store(false, Ordering::Release);
            self.service.worker_bell.notify_all();
        }
    }
}

pub fn start_worker(service: Arc<SyncService>) {
    service.enable_worker();
}

impl SyncService {
    pub fn worker_running(&self) -> bool {
        self.worker_active.load(Ordering::Acquire)
    }

    pub fn enable_worker(self: &Arc<Self>) {
        let active = match config::load(&self.home) {
            Ok(config) => config.active_backend() != SyncBackendKind::Off,
            Err(error) => matches!(error, LoadError::Unreadable(_)),
        };
        let mut worker = guard(&self.worker);
        worker.allowed = true;
        worker.desired = active;
        self.spawn_worker_locked(worker, true);
    }

    pub fn disable_worker(&self) {
        let _lan = guard(&self.lan_gate);
        let mut worker = guard(&self.worker);
        worker.allowed = false;
        worker.pending = None;
        drop(worker);
        self.worker_bell.notify_all();
        self.platform.stop_lan();
    }

    fn spawn_worker_locked(self: &Arc<Self>, mut worker: MutexGuard<'_, WorkerState>, startup_pause: bool) {
        if !worker.allowed || !worker.desired || worker.running {
            drop(worker);
            self.worker_bell.notify_all();
            return;
        }
        worker.generation = worker.generation.wrapping_add(1);
        let generation = worker.generation;
        worker.running = true;
        self.worker_active.store(true, Ordering::Release);
        drop(worker);
        let service = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("fuyu-sync".into())
            .spawn(move || service.work(generation, startup_pause));
        if let Err(error) = spawned {
            let mut worker = guard(&self.worker);
            if worker.generation == generation {
                worker.running = false;
                self.worker_active.store(false, Ordering::Release);
            }
            drop(worker);
            self.worker_bell.notify_all();
            eprintln!("could not start the sync thread: {error}");
        }
    }

    pub(super) fn sync_worker_state(self: &Arc<Self>, active: bool) {
        let mut worker = guard(&self.worker);
        worker.desired = active;
        if active {
            worker.pending = Some(merge_wake(worker.pending, Wake::Now));
            self.spawn_worker_locked(worker, false);
        } else {
            worker.pending = None;
            drop(worker);
            self.worker_bell.notify_all();
        }
    }

    pub(super) fn wake_callback(self: &Arc<Self>) -> LanWake {
        let weak = Arc::downgrade(self);
        Arc::new(move || {
            if let Some(service) = weak.upgrade() {
                service.wake(Wake::Now);
            }
        })
    }

    pub(super) fn wake(self: &Arc<Self>, wake: Wake) {
        let mut worker = guard(&self.worker);
        if !worker.allowed || !worker.desired {
            return;
        }
        worker.pending = Some(merge_wake(worker.pending, wake));
        self.spawn_worker_locked(worker, false);
    }

    fn finish_worker_if_stopped<'a>(&self, mut worker: MutexGuard<'a, WorkerState>, generation: u64, run_guard: &mut WorkerGuard) -> Option<MutexGuard<'a, WorkerState>> {
        if worker.allowed && worker.desired {
            return Some(worker);
        }
        if worker.generation == generation {
            worker.running = false;
            self.worker_active.store(false, Ordering::Release);
        }
        run_guard.disarm();
        drop(worker);
        self.worker_bell.notify_all();
        None
    }

    fn work(self: &Arc<Self>, generation: u64, startup_pause: bool) {
        let mut run_guard = WorkerGuard::new(self, generation);
        self.refresh_credential_flags();
        if startup_pause {
            let (worker, _) = self
                .worker_bell
                .wait_timeout_while(guard(&self.worker), STARTUP_PAUSE, |w| w.allowed && w.desired && w.pending.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            if self.finish_worker_if_stopped(worker, generation, &mut run_guard).is_none() {
                return;
            }
            self.platform.wait_until_decided(STARTUP_WAIT);
        }
        let mut push_at: Option<Instant> = None;
        let mut pull_at = Instant::now();
        loop {
            let due = push_at.map_or(pull_at, |push_at| push_at.min(pull_at));
            let wait = due.saturating_duration_since(Instant::now());
            let (worker, _) = self
                .worker_bell
                .wait_timeout_while(guard(&self.worker), wait, |w| w.allowed && w.desired && w.pending.is_none())
                .unwrap_or_else(PoisonError::into_inner);
            let Some(mut worker) = self.finish_worker_if_stopped(worker, generation, &mut run_guard) else {
                return;
            };
            let woken = worker.pending.take();
            drop(worker);
            if woken == Some(Wake::Changed) {
                push_at = Some(Instant::now() + PUSH_DELAY);
                continue;
            }
            self.round();
            {
                let _lan = guard(&self.lan_gate);
                if !guard(&self.worker).allowed {
                    self.platform.stop_lan();
                }
            }
            push_at = None;
            pull_at = Instant::now() + PULL_EVERY;
        }
    }
}
