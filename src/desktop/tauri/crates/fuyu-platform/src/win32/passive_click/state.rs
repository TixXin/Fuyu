use std::time::{Duration, Instant};

pub(super) const CLICK_MOVE_THRESHOLD_PX: i32 = 6;
pub(super) const DRAIN_POLL_INTERVAL: Duration = Duration::from_millis(500);
pub(super) const DRAIN_RELEASE_GRACE: Duration = Duration::from_millis(400);
pub(super) const DRAIN_HARD_TIMEOUT: Duration = Duration::from_secs(10);
pub(super) const STALE_PENDING_DOWN_GRACE: Duration = Duration::from_secs(1);
pub(super) const PENDING_DOWN_HARD_TIMEOUT: Duration = Duration::from_secs(10);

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
pub(super) struct PendingDown {
    pub(super) target: isize,
    pub(super) foreground: isize,
    pub(super) screen_x: i32,
    pub(super) screen_y: i32,
    pub(super) hit: ClientHit,
    pub(super) down_at: Instant,
    pub(super) emit_on_up: bool,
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
    PassThroughQuit,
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
    Reuse {
        generation: u64,
        cancel_drain: bool,
    },
    Spawn {
        generation: u64,
        quit_previous: bool,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DisarmPlan {
    Noop,
    QuitImmediately,
    WaitForUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DrainPollOutcome {
    KeepWaiting,
    StopTimer,
    QuitHook,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum HookPhase {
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
        entered_at: Instant,
        released_since: Option<Instant>,
    },
}

pub(super) struct HookController {
    next_generation: u64,
    phase: HookPhase,
}

pub(super) fn within_click_threshold(down_x: i32, down_y: i32, up_x: i32, up_y: i32) -> bool {
    let dx = (i64::from(up_x) - i64::from(down_x)).abs();
    let dy = (i64::from(up_y) - i64::from(down_y)).abs();
    dx <= i64::from(CLICK_MOVE_THRESHOLD_PX) && dy <= i64::from(CLICK_MOVE_THRESHOLD_PX)
}

fn next_generation_after(current: u64) -> u64 {
    let next = current.wrapping_add(1);
    if next == 0 {
        1
    } else {
        next
    }
}

fn spawn_armed(
    last_generation: u64,
    target: isize,
    quit_previous: bool,
) -> (HookPhase, u64, ArmPlan) {
    let generation = next_generation_after(last_generation);
    (
        HookPhase::Armed {
            generation,
            target,
            pending_down: None,
            reinstall_after_up: false,
        },
        generation,
        ArmPlan::Spawn {
            generation,
            quit_previous,
        },
    )
}

fn is_stale_pending_down(down: PendingDown, now: Instant, left_button_down: bool) -> bool {
    let elapsed = now.saturating_duration_since(down.down_at);
    (!left_button_down && elapsed >= STALE_PENDING_DOWN_GRACE)
        || elapsed >= PENDING_DOWN_HARD_TIMEOUT
}

fn is_stale_draining(
    pending_down: PendingDown,
    entered_at: Instant,
    released_since: Option<Instant>,
    now: Instant,
    left_button_down: bool,
) -> bool {
    is_stale_pending_down(pending_down, now, left_button_down)
        || now.saturating_duration_since(entered_at) >= DRAIN_HARD_TIMEOUT
        || released_since.is_some_and(|since| {
            left_button_down || now.saturating_duration_since(since) >= DRAIN_RELEASE_GRACE
        })
}

pub(super) fn transition_arm(
    phase: HookPhase,
    last_generation: u64,
    target: isize,
    mode: ArmMode,
    thread_alive: bool,
    now: Instant,
    left_button_down: bool,
) -> (HookPhase, u64, ArmPlan) {
    match phase {
        HookPhase::Idle => spawn_armed(last_generation, target, false),
        HookPhase::Armed {
            generation,
            pending_down,
            reinstall_after_up,
            ..
        } => {
            if !thread_alive {
                return spawn_armed(last_generation, target, false);
            }
            let stale_pending = pending_down
                .is_some_and(|down| is_stale_pending_down(down, now, left_button_down));
            let active_pending = if stale_pending { None } else { pending_down };
            let need_reinstall = stale_pending || reinstall_after_up || mode == ArmMode::Reinstall;
            if need_reinstall && active_pending.is_none() {
                return spawn_armed(last_generation, target, true);
            }
            (
                HookPhase::Armed {
                    generation,
                    target,
                    pending_down: active_pending,
                    reinstall_after_up: active_pending.is_some() && need_reinstall,
                },
                last_generation,
                ArmPlan::Reuse {
                    generation,
                    cancel_drain: false,
                },
            )
        }
        HookPhase::Draining {
            generation,
            pending_down,
            entered_at,
            released_since,
        } => {
            if !thread_alive {
                return spawn_armed(last_generation, target, false);
            }
            if is_stale_draining(
                pending_down,
                entered_at,
                released_since,
                now,
                left_button_down,
            ) {
                return spawn_armed(last_generation, target, true);
            }
            (
                HookPhase::Armed {
                    generation,
                    target,
                    pending_down: Some(pending_down),
                    reinstall_after_up: mode == ArmMode::Reinstall,
                },
                last_generation,
                ArmPlan::Reuse {
                    generation,
                    cancel_drain: true,
                },
            )
        }
    }
}

pub(super) fn transition_disarm(phase: HookPhase, now: Instant) -> (HookPhase, DisarmPlan) {
    match phase {
        HookPhase::Idle => (HookPhase::Idle, DisarmPlan::Noop),
        HookPhase::Armed {
            pending_down: None, ..
        } => (HookPhase::Idle, DisarmPlan::QuitImmediately),
        HookPhase::Armed {
            generation,
            pending_down: Some(mut down),
            ..
        } => {
            down.emit_on_up = false;
            (
                HookPhase::Draining {
                    generation,
                    pending_down: down,
                    entered_at: now,
                    released_since: None,
                },
                DisarmPlan::WaitForUp,
            )
        }
        HookPhase::Draining { .. } => (phase, DisarmPlan::WaitForUp),
    }
}

pub(super) fn transition_drain_poll(
    phase: HookPhase,
    generation: u64,
    now: Instant,
    left_button_down: bool,
) -> (HookPhase, DrainPollOutcome) {
    match phase {
        HookPhase::Idle => (HookPhase::Idle, DrainPollOutcome::QuitHook),
        HookPhase::Armed {
            generation: current,
            ..
        } => {
            if current == generation {
                (phase, DrainPollOutcome::StopTimer)
            } else {
                (phase, DrainPollOutcome::QuitHook)
            }
        }
        HookPhase::Draining {
            generation: current,
            pending_down,
            entered_at,
            released_since,
        } => {
            if current != generation {
                return (phase, DrainPollOutcome::QuitHook);
            }
            if now.saturating_duration_since(entered_at) >= DRAIN_HARD_TIMEOUT {
                return (HookPhase::Idle, DrainPollOutcome::QuitHook);
            }
            match released_since {
                Some(since) => {
                    if left_button_down
                        || now.saturating_duration_since(since) >= DRAIN_RELEASE_GRACE
                    {
                        (HookPhase::Idle, DrainPollOutcome::QuitHook)
                    } else {
                        (phase, DrainPollOutcome::KeepWaiting)
                    }
                }
                None => {
                    if left_button_down {
                        (phase, DrainPollOutcome::KeepWaiting)
                    } else {
                        (
                            HookPhase::Draining {
                                generation: current,
                                pending_down,
                                entered_at,
                                released_since: Some(now),
                            },
                            DrainPollOutcome::KeepWaiting,
                        )
                    }
                }
            }
        }
    }
}

pub(super) fn transition_mouse_event(
    phase: HookPhase,
    generation: u64,
    input: MouseInput,
    now: Instant,
) -> (HookPhase, MouseOutcome) {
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
                return (phase, MouseOutcome::PassThrough);
            }
            match phase {
                HookPhase::Idle => (HookPhase::Idle, MouseOutcome::PassThrough),
                HookPhase::Draining {
                    generation: current,
                    ..
                } => {
                    if current != generation {
                        return (phase, MouseOutcome::PassThrough);
                    }
                    (HookPhase::Idle, MouseOutcome::PassThroughQuit)
                }
                HookPhase::Armed {
                    generation: current,
                    target,
                    pending_down,
                    reinstall_after_up,
                } => {
                    if current != generation {
                        return (phase, MouseOutcome::PassThrough);
                    }
                    if let Some(hit) = hit.filter(|_| !foreground_is_target && should_protect) {
                        return (
                            HookPhase::Armed {
                                generation: current,
                                target,
                                pending_down: Some(PendingDown {
                                    target,
                                    foreground,
                                    screen_x,
                                    screen_y,
                                    hit,
                                    down_at: now,
                                    emit_on_up: true,
                                }),
                                reinstall_after_up,
                            },
                            MouseOutcome::SwallowDown,
                        );
                    }
                    let cleared = pending_down.is_some();
                    let outcome = if cleared && reinstall_after_up {
                        MouseOutcome::PassThroughReinstall
                    } else {
                        MouseOutcome::PassThrough
                    };
                    (
                        HookPhase::Armed {
                            generation: current,
                            target,
                            pending_down: None,
                            reinstall_after_up: if cleared { false } else { reinstall_after_up },
                        },
                        outcome,
                    )
                }
            }
        }
        MouseInput::LeftUp {
            injected,
            screen_x,
            screen_y,
            modifiers,
        } => {
            if injected {
                return (phase, MouseOutcome::PassThrough);
            }
            match phase {
                HookPhase::Idle => (HookPhase::Idle, MouseOutcome::PassThrough),
                HookPhase::Armed {
                    generation: current,
                    target,
                    pending_down,
                    reinstall_after_up,
                } => {
                    if current != generation {
                        return (phase, MouseOutcome::PassThrough);
                    }
                    let Some(down) = pending_down else {
                        return (phase, MouseOutcome::PassThrough);
                    };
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
                    (
                        HookPhase::Armed {
                            generation: current,
                            target,
                            pending_down: None,
                            reinstall_after_up: false,
                        },
                        MouseOutcome::SwallowUp {
                            emit,
                            quit_hook: false,
                            reinstall_hook: reinstall_after_up,
                        },
                    )
                }
                HookPhase::Draining {
                    generation: current,
                    ..
                } => {
                    if current != generation {
                        return (phase, MouseOutcome::PassThrough);
                    }
                    (
                        HookPhase::Idle,
                        MouseOutcome::SwallowUp {
                            emit: None,
                            quit_hook: true,
                            reinstall_hook: false,
                        },
                    )
                }
            }
        }
    }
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
        }
    }

    pub(super) fn arm(
        &mut self,
        target: isize,
        mode: ArmMode,
        thread_alive: bool,
        now: Instant,
        left_button_down: bool,
    ) -> ArmPlan {
        let (phase, next_generation, plan) = transition_arm(
            self.phase,
            self.next_generation,
            target,
            mode,
            thread_alive,
            now,
            left_button_down,
        );
        self.phase = phase;
        self.next_generation = next_generation;
        plan
    }

    pub(super) fn disarm(&mut self, now: Instant) -> DisarmPlan {
        let (phase, plan) = transition_disarm(self.phase, now);
        self.phase = phase;
        plan
    }

    pub(super) fn handle_mouse_event(
        &mut self,
        generation: u64,
        input: MouseInput,
        now: Instant,
    ) -> MouseOutcome {
        let (phase, outcome) = transition_mouse_event(self.phase, generation, input, now);
        self.phase = phase;
        outcome
    }

    pub(super) fn poll_drain(
        &mut self,
        generation: u64,
        now: Instant,
        left_button_down: bool,
    ) -> DrainPollOutcome {
        let (phase, outcome) = transition_drain_poll(self.phase, generation, now, left_button_down);
        self.phase = phase;
        outcome
    }

    pub(super) fn is_draining(&self, generation: u64) -> bool {
        matches!(
            self.phase,
            HookPhase::Draining {
                generation: current,
                ..
            } if current == generation
        )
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
