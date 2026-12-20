use std::time::{Duration, Instant};

pub(super) const CLICK_MOVE_THRESHOLD_PX: i32 = 6;
pub(super) const DRAIN_TIMEOUT: Duration = Duration::from_millis(500);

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
        }
    }

    fn bump_generation(&mut self) -> u64 {
        self.next_generation = self.next_generation.wrapping_add(1);
        if self.next_generation == 0 {
            self.next_generation = 1;
        }
        self.next_generation
    }

    pub(super) fn arm(&mut self, target: isize, mode: ArmMode, thread_alive: bool) -> ArmPlan {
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
                if mode == ArmMode::Reinstall && pending_down.is_none() {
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
                    pending_down,
                    reinstall_after_up: reinstall_after_up || mode == ArmMode::Reinstall,
                };
                ArmPlan::Reuse {
                    generation,
                    cancel_drain: false,
                }
            }
            HookPhase::Draining {
                generation,
                pending_down,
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
                self.phase = HookPhase::Armed {
                    generation,
                    target,
                    pending_down: Some(pending_down),
                    reinstall_after_up: mode == ArmMode::Reinstall,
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

    pub(super) fn handle_mouse_event(&mut self, generation: u64, input: MouseInput) -> MouseOutcome {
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
                if injected || foreground_is_target || !should_protect {
                    return MouseOutcome::PassThrough;
                }
                let Some(hit) = hit else {
                    return MouseOutcome::PassThrough;
                };
                let HookPhase::Armed {
                    generation: current,
                    target,
                    pending_down,
                    ..
                } = &mut self.phase
                else {
                    return MouseOutcome::PassThrough;
                };
                if *current != generation {
                    return MouseOutcome::PassThrough;
                }
                *pending_down = Some(PendingDown {
                    target: *target,
                    foreground,
                    screen_x,
                    screen_y,
                    hit,
                    emit_on_up: true,
                });
                MouseOutcome::SwallowDown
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
                        let emit = (down.emit_on_up
                            && within_click_threshold(down.screen_x, down.screen_y, screen_x, screen_y))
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
                        let reinstall_hook = std::mem::take(reinstall_after_up);
                        MouseOutcome::SwallowUp {
                            emit,
                            quit_hook: false,
                            reinstall_hook,
                        }
                    }
                    HookPhase::Draining {
                        generation: current, ..
                    } => {
                        if *current != generation {
                            return MouseOutcome::PassThrough;
                        }
                        self.phase = HookPhase::Idle;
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
            HookPhase::Armed { generation, .. } | HookPhase::Draining { generation, .. } => generation,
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
