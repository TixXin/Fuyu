use std::time::{Duration, Instant};

pub(super) const CLICK_MOVE_THRESHOLD_PX: i32 = 6;
pub(super) const DRAIN_POLL_INTERVAL: Duration = Duration::from_millis(500);
pub(super) const HOOK_DEAD_GRACE: Duration = Duration::from_millis(400);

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
pub(super) struct CursorPoint {
    pub(super) x: i32,
    pub(super) y: i32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HookHeartbeat {
    pub(super) callback_seq: u64,
    pub(super) cursor: Option<CursorPoint>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct HookLiveness {
    pub(super) last_callback_seq: u64,
    pub(super) last_cursor: Option<CursorPoint>,
    pub(super) silent_move_since: Option<Instant>,
    pub(super) dead: bool,
}

impl HookLiveness {
    pub(super) fn new(sample: HookHeartbeat) -> Self {
        Self {
            last_callback_seq: sample.callback_seq,
            last_cursor: sample.cursor,
            silent_move_since: None,
            dead: false,
        }
    }

    pub(super) fn from_event(callback_seq: u64, screen_x: i32, screen_y: i32) -> Self {
        Self {
            last_callback_seq: callback_seq,
            last_cursor: Some(CursorPoint {
                x: screen_x,
                y: screen_y,
            }),
            silent_move_since: None,
            dead: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct PendingDown {
    pub(super) target: isize,
    pub(super) foreground: isize,
    pub(super) screen_x: i32,
    pub(super) screen_y: i32,
    pub(super) hit: ClientHit,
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
    SwallowDown,
    SwallowUp {
        emit: Option<PassiveClick>,
        quit_hook: bool,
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
        liveness: HookLiveness,
    },
    Draining {
        generation: u64,
        pending_down: PendingDown,
        liveness: HookLiveness,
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

fn carry_pending_for_target(pending_down: Option<PendingDown>, target: isize) -> Option<PendingDown> {
    pending_down.map(|mut down| {
        if down.target != target {
            down.emit_on_up = false;
        }
        down
    })
}

pub(super) fn observe_liveness(
    liveness: HookLiveness,
    sample: HookHeartbeat,
    now: Instant,
) -> HookLiveness {
    if sample.callback_seq != liveness.last_callback_seq {
        return HookLiveness {
            last_callback_seq: sample.callback_seq,
            last_cursor: sample.cursor.or(liveness.last_cursor),
            silent_move_since: None,
            dead: false,
        };
    }
    if liveness.dead {
        return HookLiveness {
            last_cursor: sample.cursor.or(liveness.last_cursor),
            ..liveness
        };
    }
    let Some(cursor) = sample.cursor else {
        return liveness;
    };
    let Some(previous_cursor) = liveness.last_cursor else {
        return HookLiveness {
            last_cursor: Some(cursor),
            ..liveness
        };
    };
    match liveness.silent_move_since {
        Some(since) => HookLiveness {
            last_cursor: Some(cursor),
            silent_move_since: Some(since),
            dead: now.saturating_duration_since(since) >= HOOK_DEAD_GRACE,
            ..liveness
        },
        None => {
            if cursor != previous_cursor {
                HookLiveness {
                    last_cursor: Some(cursor),
                    silent_move_since: Some(now),
                    dead: false,
                    ..liveness
                }
            } else {
                liveness
            }
        }
    }
}

pub(super) fn transition_plan_arm(
    phase: HookPhase,
    last_generation: u64,
    target: isize,
    mode: ArmMode,
    thread_alive: bool,
    heartbeat: HookHeartbeat,
    now: Instant,
) -> (HookPhase, u64, ArmPlan) {
    match phase {
        HookPhase::Idle => {
            let generation = next_generation_after(last_generation);
            (
                HookPhase::Idle,
                generation,
                ArmPlan::Spawn {
                    generation,
                    quit_previous: false,
                },
            )
        }
        HookPhase::Armed {
            generation,
            target: current_target,
            pending_down,
            liveness,
        } => {
            if !thread_alive {
                let next_gen = next_generation_after(last_generation);
                return (
                    HookPhase::Idle,
                    next_gen,
                    ArmPlan::Spawn {
                        generation: next_gen,
                        quit_previous: false,
                    },
                );
            }
            let observed = observe_liveness(liveness, heartbeat, now);
            if mode == ArmMode::Reinstall || observed.dead {
                let next_gen = next_generation_after(last_generation);
                return (
                    HookPhase::Armed {
                        generation,
                        target: current_target,
                        pending_down,
                        liveness: observed,
                    },
                    next_gen,
                    ArmPlan::Spawn {
                        generation: next_gen,
                        quit_previous: true,
                    },
                );
            }
            (
                HookPhase::Armed {
                    generation,
                    target,
                    pending_down: carry_pending_for_target(pending_down, target),
                    liveness: observed,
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
            liveness,
        } => {
            if !thread_alive {
                let next_gen = next_generation_after(last_generation);
                return (
                    HookPhase::Idle,
                    next_gen,
                    ArmPlan::Spawn {
                        generation: next_gen,
                        quit_previous: false,
                    },
                );
            }
            let observed = observe_liveness(liveness, heartbeat, now);
            if mode == ArmMode::Reinstall || observed.dead {
                let next_gen = next_generation_after(last_generation);
                return (
                    HookPhase::Draining {
                        generation,
                        pending_down,
                        liveness: observed,
                    },
                    next_gen,
                    ArmPlan::Spawn {
                        generation: next_gen,
                        quit_previous: true,
                    },
                );
            }
            (
                HookPhase::Armed {
                    generation,
                    target,
                    pending_down: Some(pending_down),
                    liveness: observed,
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

pub(super) fn transition_commit_spawn(
    phase: HookPhase,
    generation: u64,
    target: isize,
    heartbeat: HookHeartbeat,
    now: Instant,
) -> HookPhase {
    let carried_pending = match phase {
        HookPhase::Idle => None,
        HookPhase::Armed {
            pending_down,
            liveness,
            ..
        } => {
            let observed = observe_liveness(liveness, heartbeat, now);
            if observed.dead {
                None
            } else {
                carry_pending_for_target(pending_down, target)
            }
        }
        HookPhase::Draining {
            pending_down,
            liveness,
            ..
        } => {
            let observed = observe_liveness(liveness, heartbeat, now);
            if observed.dead {
                None
            } else {
                Some(pending_down)
            }
        }
    };
    HookPhase::Armed {
        generation,
        target,
        pending_down: carried_pending,
        liveness: HookLiveness::new(heartbeat),
    }
}

pub(super) fn transition_disarm(
    phase: HookPhase,
    heartbeat: HookHeartbeat,
    now: Instant,
) -> (HookPhase, DisarmPlan) {
    match phase {
        HookPhase::Idle => (HookPhase::Idle, DisarmPlan::Noop),
        HookPhase::Armed {
            pending_down: None, ..
        } => (HookPhase::Idle, DisarmPlan::QuitImmediately),
        HookPhase::Armed {
            generation,
            pending_down: Some(mut down),
            liveness,
            ..
        } => {
            let observed = observe_liveness(liveness, heartbeat, now);
            if observed.dead {
                return (HookPhase::Idle, DisarmPlan::QuitImmediately);
            }
            down.emit_on_up = false;
            (
                HookPhase::Draining {
                    generation,
                    pending_down: down,
                    liveness: observed,
                },
                DisarmPlan::WaitForUp,
            )
        }
        HookPhase::Draining {
            generation,
            pending_down,
            liveness,
        } => {
            let observed = observe_liveness(liveness, heartbeat, now);
            if observed.dead {
                return (HookPhase::Idle, DisarmPlan::QuitImmediately);
            }
            (
                HookPhase::Draining {
                    generation,
                    pending_down,
                    liveness: observed,
                },
                DisarmPlan::WaitForUp,
            )
        }
    }
}

pub(super) fn transition_drain_poll(
    phase: HookPhase,
    generation: u64,
    heartbeat: HookHeartbeat,
    now: Instant,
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
            liveness,
        } => {
            if current != generation {
                return (phase, DrainPollOutcome::QuitHook);
            }
            let observed = observe_liveness(liveness, heartbeat, now);
            if observed.dead {
                (HookPhase::Idle, DrainPollOutcome::QuitHook)
            } else {
                (
                    HookPhase::Draining {
                        generation: current,
                        pending_down,
                        liveness: observed,
                    },
                    DrainPollOutcome::KeepWaiting,
                )
            }
        }
    }
}

pub(super) fn transition_mouse_event(
    phase: HookPhase,
    generation: u64,
    input: MouseInput,
    callback_seq: u64,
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
                    ..
                } => {
                    if current != generation {
                        return (phase, MouseOutcome::PassThrough);
                    }
                    let liveness = HookLiveness::from_event(callback_seq, screen_x, screen_y);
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
                                    emit_on_up: true,
                                }),
                                liveness,
                            },
                            MouseOutcome::SwallowDown,
                        );
                    }
                    (
                        HookPhase::Armed {
                            generation: current,
                            target,
                            pending_down: None,
                            liveness,
                        },
                        MouseOutcome::PassThrough,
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
                    ..
                } => {
                    if current != generation {
                        return (phase, MouseOutcome::PassThrough);
                    }
                    let liveness = HookLiveness::from_event(callback_seq, screen_x, screen_y);
                    let Some(down) = pending_down else {
                        return (
                            HookPhase::Armed {
                                generation: current,
                                target,
                                pending_down: None,
                                liveness,
                            },
                            MouseOutcome::PassThrough,
                        );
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
                            liveness,
                        },
                        MouseOutcome::SwallowUp {
                            emit,
                            quit_hook: false,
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

    pub(super) fn plan_arm(
        &mut self,
        target: isize,
        mode: ArmMode,
        thread_alive: bool,
        heartbeat: HookHeartbeat,
        now: Instant,
    ) -> ArmPlan {
        let (phase, next_generation, plan) = transition_plan_arm(
            self.phase,
            self.next_generation,
            target,
            mode,
            thread_alive,
            heartbeat,
            now,
        );
        self.phase = phase;
        self.next_generation = next_generation;
        plan
    }

    pub(super) fn commit_spawn(
        &mut self,
        generation: u64,
        target: isize,
        heartbeat: HookHeartbeat,
        now: Instant,
    ) {
        self.phase = transition_commit_spawn(self.phase, generation, target, heartbeat, now);
    }

    pub(super) fn disarm(&mut self, heartbeat: HookHeartbeat, now: Instant) -> DisarmPlan {
        let (phase, plan) = transition_disarm(self.phase, heartbeat, now);
        self.phase = phase;
        plan
    }

    pub(super) fn handle_mouse_event(
        &mut self,
        generation: u64,
        input: MouseInput,
        callback_seq: u64,
    ) -> MouseOutcome {
        let (phase, outcome) = transition_mouse_event(self.phase, generation, input, callback_seq);
        self.phase = phase;
        outcome
    }

    pub(super) fn poll_drain(
        &mut self,
        generation: u64,
        heartbeat: HookHeartbeat,
        now: Instant,
    ) -> DrainPollOutcome {
        let (phase, outcome) = transition_drain_poll(self.phase, generation, heartbeat, now);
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
