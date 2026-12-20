use std::{
    panic,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc, Mutex, PoisonError,
    },
    thread,
    time::{Duration, Instant},
};

pub(super) const CLICK_MOVE_THRESHOLD_PX: i32 = 6;
pub(super) const DRAIN_TIMEOUT: Duration = Duration::from_millis(500);
pub(super) const PENDING_DOWN_TIMEOUT: Duration = Duration::from_secs(2);

pub(super) type ClickHandler = Arc<dyn Fn(PassiveClick) + Send + Sync + 'static>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArmMode {
    Reuse,
    Reinstall,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PassiveClick {
    pub target: isize,
    pub foreground: isize,
    pub client_x: i32,
    pub client_y: i32,
    pub client_width: i32,
    pub client_height: i32,
    pub shift: bool,
    pub ctrl: bool,
    pub alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ClientHit {
    pub(super) x: i32,
    pub(super) y: i32,
    pub(super) width: i32,
    pub(super) height: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Modifiers {
    pub(super) shift: bool,
    pub(super) ctrl: bool,
    pub(super) alt: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct PendingDown {
    target: isize,
    foreground: isize,
    screen_x: i32,
    screen_y: i32,
    hit: ClientHit,
    emit_on_up: bool,
    deadline: Instant,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MouseInput {
    LeftDown {
        injected: bool,
        screen_x: i32,
        screen_y: i32,
        hit: Option<ClientHit>,
        foreground: isize,
        foreground_is_target: bool,
        should_protect: bool,
    },
    LeftUp {
        injected: bool,
        screen_x: i32,
        screen_y: i32,
        modifiers: Modifiers,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MouseOutcome {
    PassThrough,
    PassThroughReinstall,
    SwallowDown,
    SwallowUp {
        emit: Option<PassiveClick>,
        quit_hook: bool,
        reinstall_hook: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ArmPlan {
    Reuse { generation: u64, cancel_drain: bool },
    Spawn { generation: u64, quit_previous: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DisarmPlan {
    Noop,
    QuitImmediately,
    WaitForUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HookPhase {
    Idle,
    Armed {
        generation: u64,
        target: isize,
        pending_down: Option<PendingDown>,
        reinstall_after_up: bool,
    },
    Draining {
        generation: u64,
        pending_down: PendingDown,
        deadline: Instant,
    },
}

pub(super) struct HookController {
    next_generation: u64,
    phase: HookPhase,
    drain_timeout: Duration,
    pending_down_timeout: Duration,
}

pub(super) fn within_click_threshold(down_x: i32, down_y: i32, up_x: i32, up_y: i32) -> bool {
    let dx = (i64::from(up_x) - i64::from(down_x)).abs();
    let dy = (i64::from(up_y) - i64::from(down_y)).abs();
    dx <= i64::from(CLICK_MOVE_THRESHOLD_PX) && dy <= i64::from(CLICK_MOVE_THRESHOLD_PX)
}

impl Default for HookController {
    fn default() -> Self {
        Self::new()
    }
}

impl HookController {
    pub(super) const fn new() -> Self {
        Self {
            next_generation: 0,
            phase: HookPhase::Idle,
            drain_timeout: DRAIN_TIMEOUT,
            pending_down_timeout: PENDING_DOWN_TIMEOUT,
        }
    }

    fn bump_generation(&mut self) -> u64 {
        self.next_generation = self.next_generation.wrapping_add(1);
        if self.next_generation == 0 {
            self.next_generation = 1;
        }
        self.next_generation
    }

    pub(super) fn arm(
        &mut self,
        target: isize,
        mode: ArmMode,
        thread_alive: bool,
        now: Instant,
    ) -> ArmPlan {
        match self.phase {
            HookPhase::Idle => {
                let generation = self.bump_generation();
                self.phase = HookPhase::Armed {
                    generation,
                    target,
                    pending_down: None,
                    reinstall_after_up: false,
                };
                ArmPlan::Spawn {
                    generation,
                    quit_previous: false,
                }
            }
            HookPhase::Armed {
                generation,
                pending_down,
                reinstall_after_up,
                ..
            } => {
                if !thread_alive {
                    let next = self.bump_generation();
                    self.phase = HookPhase::Armed {
                        generation: next,
                        target,
                        pending_down: None,
                        reinstall_after_up: false,
                    };
                    return ArmPlan::Spawn {
                        generation: next,
                        quit_previous: false,
                    };
                }
                let live_pending = pending_down.filter(|down| now < down.deadline);
                let need_reinstall = reinstall_after_up || mode == ArmMode::Reinstall;
                if need_reinstall && live_pending.is_none() {
                    let next = self.bump_generation();
                    self.phase = HookPhase::Armed {
                        generation: next,
                        target,
                        pending_down: None,
                        reinstall_after_up: false,
                    };
                    return ArmPlan::Spawn {
                        generation: next,
                        quit_previous: true,
                    };
                }
                self.phase = HookPhase::Armed {
                    generation,
                    target,
                    pending_down: live_pending,
                    reinstall_after_up: live_pending.is_some() && need_reinstall,
                };
                ArmPlan::Reuse {
                    generation,
                    cancel_drain: false,
                }
            }
            HookPhase::Draining {
                generation,
                pending_down,
                deadline,
            } => {
                if !thread_alive {
                    let next = self.bump_generation();
                    self.phase = HookPhase::Armed {
                        generation: next,
                        target,
                        pending_down: None,
                        reinstall_after_up: false,
                    };
                    return ArmPlan::Spawn {
                        generation: next,
                        quit_previous: false,
                    };
                }
                let live_pending =
                    (now < deadline && now < pending_down.deadline).then_some(pending_down);
                if mode == ArmMode::Reinstall && live_pending.is_none() {
                    let next = self.bump_generation();
                    self.phase = HookPhase::Armed {
                        generation: next,
                        target,
                        pending_down: None,
                        reinstall_after_up: false,
                    };
                    return ArmPlan::Spawn {
                        generation: next,
                        quit_previous: true,
                    };
                }
                self.phase = HookPhase::Armed {
                    generation,
                    target,
                    pending_down: live_pending,
                    reinstall_after_up: live_pending.is_some() && mode == ArmMode::Reinstall,
                };
                ArmPlan::Reuse {
                    generation,
                    cancel_drain: true,
                }
            }
        }
    }

    pub(super) fn disarm(&mut self, now: Instant) -> DisarmPlan {
        match self.phase {
            HookPhase::Idle => DisarmPlan::Noop,
            HookPhase::Armed {
                pending_down: None, ..
            } => {
                self.phase = HookPhase::Idle;
                DisarmPlan::QuitImmediately
            }
            HookPhase::Armed {
                generation,
                pending_down: Some(mut down),
                ..
            } => {
                if now >= down.deadline {
                    self.phase = HookPhase::Idle;
                    return DisarmPlan::QuitImmediately;
                }
                down.emit_on_up = false;
                self.phase = HookPhase::Draining {
                    generation,
                    pending_down: down,
                    deadline: now + self.drain_timeout,
                };
                DisarmPlan::WaitForUp
            }
            HookPhase::Draining { deadline, .. } => {
                if now >= deadline {
                    self.phase = HookPhase::Idle;
                    DisarmPlan::QuitImmediately
                } else {
                    DisarmPlan::WaitForUp
                }
            }
        }
    }

    pub(super) fn handle_mouse_event(
        &mut self,
        generation: u64,
        input: MouseInput,
        now: Instant,
    ) -> MouseOutcome {
        match input {
            MouseInput::LeftDown {
                injected,
                screen_x,
                screen_y,
                hit,
                foreground,
                foreground_is_target,
                should_protect,
            } => {
                if injected {
                    return MouseOutcome::PassThrough;
                }
                let HookPhase::Armed {
                    generation: current,
                    target,
                    pending_down,
                    reinstall_after_up,
                } = &mut self.phase
                else {
                    return MouseOutcome::PassThrough;
                };
                if *current != generation {
                    return MouseOutcome::PassThrough;
                }
                if let Some(hit) = hit.filter(|_| !foreground_is_target && should_protect) {
                    *pending_down = Some(PendingDown {
                        target: *target,
                        foreground,
                        screen_x,
                        screen_y,
                        hit,
                        emit_on_up: true,
                        deadline: now + self.pending_down_timeout,
                    });
                    return MouseOutcome::SwallowDown;
                }
                let cleared = pending_down.take().is_some();
                if cleared && std::mem::take(reinstall_after_up) {
                    MouseOutcome::PassThroughReinstall
                } else {
                    MouseOutcome::PassThrough
                }
            }
            MouseInput::LeftUp {
                injected,
                screen_x,
                screen_y,
                modifiers,
            } => {
                if injected {
                    return MouseOutcome::PassThrough;
                }
                match &mut self.phase {
                    HookPhase::Idle => MouseOutcome::PassThrough,
                    HookPhase::Armed {
                        generation: current,
                        pending_down,
                        reinstall_after_up,
                        ..
                    } => {
                        if *current != generation {
                            return MouseOutcome::PassThrough;
                        }
                        let Some(down) = pending_down.take() else {
                            return MouseOutcome::PassThrough;
                        };
                        let reinstall_hook = std::mem::take(reinstall_after_up);
                        if now >= down.deadline {
                            return if reinstall_hook {
                                MouseOutcome::PassThroughReinstall
                            } else {
                                MouseOutcome::PassThrough
                            };
                        }
                        let emit = (down.emit_on_up
                            && within_click_threshold(
                                down.screen_x,
                                down.screen_y,
                                screen_x,
                                screen_y,
                            ))
                        .then_some(PassiveClick {
                            target: down.target,
                            foreground: down.foreground,
                            client_x: down.hit.x,
                            client_y: down.hit.y,
                            client_width: down.hit.width,
                            client_height: down.hit.height,
                            shift: modifiers.shift,
                            ctrl: modifiers.ctrl,
                            alt: modifiers.alt,
                        });
                        MouseOutcome::SwallowUp {
                            emit,
                            quit_hook: false,
                            reinstall_hook,
                        }
                    }
                    HookPhase::Draining {
                        generation: current,
                        deadline,
                        ..
                    } => {
                        if *current != generation {
                            return MouseOutcome::PassThrough;
                        }
                        let expired = now >= *deadline;
                        self.phase = HookPhase::Idle;
                        if expired {
                            return MouseOutcome::PassThrough;
                        }
                        MouseOutcome::SwallowUp {
                            emit: None,
                            quit_hook: true,
                            reinstall_hook: false,
                        }
                    }
                }
            }
        }
    }

    pub(super) fn check_timeout(&mut self, generation: u64, now: Instant) -> bool {
        if let HookPhase::Draining {
            generation: current,
            deadline,
            ..
        } = self.phase
        {
            if current == generation && now >= deadline {
                self.phase = HookPhase::Idle;
                return true;
            }
        }
        false
    }

    pub(super) fn remaining_drain_timeout(&self, generation: u64, now: Instant) -> Option<Duration> {
        match self.phase {
            HookPhase::Draining {
                generation: current,
                deadline,
                ..
            } if current == generation => Some(deadline.saturating_duration_since(now)),
            _ => None,
        }
    }

    pub(super) fn on_thread_exit(&mut self, generation: u64) -> bool {
        if self.active_generation() == generation {
            self.phase = HookPhase::Idle;
            return true;
        }
        false
    }

    pub(super) fn on_spawn_failed(&mut self, generation: u64) -> bool {
        self.on_thread_exit(generation)
    }

    pub(super) fn active_generation(&self) -> u64 {
        match self.phase {
            HookPhase::Idle => 0,
            HookPhase::Armed { generation, .. } | HookPhase::Draining { generation, .. } => {
                generation
            }
        }
    }

    pub(super) fn armed_target(&self) -> isize {
        match self.phase {
            HookPhase::Armed { target, .. } => target,
            HookPhase::Idle | HookPhase::Draining { .. } => 0,
        }
    }

    pub(super) fn has_pending_down(&self) -> bool {
        matches!(
            self.phase,
            HookPhase::Armed {
                pending_down: Some(_),
                ..
            } | HookPhase::Draining { .. }
        )
    }

    pub(super) fn is_idle(&self) -> bool {
        matches!(self.phase, HookPhase::Idle)
    }
}

struct DispatchItem {
    click: PassiveClick,
    handler: ClickHandler,
}

struct DispatchWorker {
    tx: mpsc::Sender<DispatchItem>,
    cancelled: Arc<AtomicBool>,
    alive: Arc<AtomicBool>,
}

impl DispatchWorker {
    fn is_alive(&self) -> bool {
        self.alive.load(Ordering::Acquire)
    }

    fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
    }
}

struct DispatchSlot {
    generation: u64,
    handler: ClickHandler,
    worker: Option<DispatchWorker>,
}

struct WorkerAliveGuard(Arc<AtomicBool>);

impl Drop for WorkerAliveGuard {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

pub(super) struct ClickDispatcher {
    slot: Mutex<Option<DispatchSlot>>,
}

impl ClickDispatcher {
    pub(super) const fn new() -> Self {
        Self {
            slot: Mutex::new(None),
        }
    }

    fn spawn_worker() -> std::io::Result<DispatchWorker> {
        let (tx, rx) = mpsc::channel::<DispatchItem>();
        let cancelled = Arc::new(AtomicBool::new(false));
        let alive = Arc::new(AtomicBool::new(true));
        let worker_cancelled = Arc::clone(&cancelled);
        let worker_alive = Arc::clone(&alive);
        thread::Builder::new()
            .name("fuyu-passive-click-dispatch".into())
            .spawn(move || {
                let _guard = WorkerAliveGuard(worker_alive);
                while let Ok(item) = rx.recv() {
                    if worker_cancelled.load(Ordering::Acquire) {
                        break;
                    }
                    let _ = panic::catch_unwind(panic::AssertUnwindSafe(|| {
                        (item.handler)(item.click);
                    }));
                }
            })?;
        Ok(DispatchWorker {
            tx,
            cancelled,
            alive,
        })
    }

    pub(super) fn ensure(&self, generation: u64, handler: ClickHandler) -> std::io::Result<()> {
        {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(slot) = guard.as_mut() {
                if slot.worker.as_ref().is_some_and(DispatchWorker::is_alive) {
                    slot.generation = generation;
                    slot.handler = handler;
                    return Ok(());
                }
                if let Some(dead) = slot.worker.take() {
                    dead.cancel();
                }
            }
        }
        let worker = Self::spawn_worker()?;
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = guard.as_mut() {
            if slot.worker.as_ref().is_some_and(DispatchWorker::is_alive) {
                worker.cancel();
                slot.generation = generation;
                slot.handler = handler;
                return Ok(());
            }
            if let Some(dead) = slot.worker.take() {
                dead.cancel();
            }
            slot.generation = generation;
            slot.handler = handler;
            slot.worker = Some(worker);
        } else {
            *guard = Some(DispatchSlot {
                generation,
                handler,
                worker: Some(worker),
            });
        }
        Ok(())
    }

    pub(super) fn clear(&self) {
        let removed = {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some(worker) = guard.as_ref().and_then(|slot| slot.worker.as_ref()) {
                worker.cancel();
            }
            guard.take()
        };
        drop(removed);
    }

    pub(super) fn clear_for(&self, generation: u64) {
        let removed = {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            if guard
                .as_ref()
                .is_some_and(|slot| slot.generation == generation)
            {
                let removed = guard.take();
                if let Some(worker) = removed.as_ref().and_then(|slot| slot.worker.as_ref()) {
                    worker.cancel();
                }
                removed
            } else {
                None
            }
        };
        drop(removed);
    }

    pub(super) fn dispatch(&self, click: PassiveClick) -> bool {
        let retry = {
            let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
            let Some(slot) = guard.as_mut() else {
                return false;
            };
            let item = DispatchItem {
                click,
                handler: Arc::clone(&slot.handler),
            };
            if let Some(worker) = slot.worker.as_ref() {
                if worker.is_alive() {
                    match worker.tx.send(item) {
                        Ok(()) => return true,
                        Err(mpsc::SendError(unsent)) => {
                            if let Some(dead) = slot.worker.take() {
                                dead.cancel();
                            }
                            (slot.generation, unsent)
                        }
                    }
                } else {
                    if let Some(dead) = slot.worker.take() {
                        dead.cancel();
                    }
                    (slot.generation, item)
                }
            } else {
                (slot.generation, item)
            }
        };
        let (generation, item) = retry;
        let Ok(new_worker) = Self::spawn_worker() else {
            return false;
        };
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(slot) = guard.as_mut() else {
            new_worker.cancel();
            return false;
        };
        if slot.generation != generation {
            new_worker.cancel();
            return false;
        }
        if let Some(existing) = slot.worker.as_ref() {
            if existing.is_alive() {
                new_worker.cancel();
                return existing.tx.send(item).is_ok();
            }
            if let Some(dead) = slot.worker.take() {
                dead.cancel();
            }
        }
        let sent = new_worker.tx.send(item).is_ok();
        if sent {
            slot.worker = Some(new_worker);
        } else {
            new_worker.cancel();
        }
        sent
    }

    #[cfg(test)]
    pub(super) fn hold_lock_for_test<R>(&self, f: impl FnOnce() -> R) -> R {
        let _guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        f()
    }

    #[cfg(test)]
    pub(super) fn inject_dead_worker_for_test(
        &self,
        generation: u64,
        handler: ClickHandler,
        marked_alive: bool,
    ) {
        let (tx, rx) = mpsc::channel::<DispatchItem>();
        drop(rx);
        let dead = DispatchWorker {
            tx,
            cancelled: Arc::new(AtomicBool::new(false)),
            alive: Arc::new(AtomicBool::new(marked_alive)),
        };
        let mut guard = self.slot.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(old) = guard.as_ref().and_then(|slot| slot.worker.as_ref()) {
            old.cancel();
        }
        *guard = Some(DispatchSlot {
            generation,
            handler,
            worker: Some(dead),
        });
    }
}
