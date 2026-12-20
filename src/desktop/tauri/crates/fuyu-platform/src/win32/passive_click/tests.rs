use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use super::{
    dispatch::{ClickDispatcher, ClickHandler},
    state::{
        observe_liveness, transition_commit_spawn, transition_disarm, transition_drain_poll,
        transition_mouse_event, transition_plan_arm, within_click_threshold, ArmMode, ArmPlan,
        ClientHit, CursorPoint, DisarmPlan, DrainPollOutcome, HookController, HookHeartbeat,
        HookLiveness, HookPhase, Modifiers, MouseInput, MouseOutcome, PassiveClick,
        CLICK_MOVE_THRESHOLD_PX, DRAIN_POLL_INTERVAL, HOOK_DEAD_GRACE,
    },
};

const TARGET: isize = 0x1001;
const TARGET_2: isize = 0x1002;
const FOREGROUND: isize = 0x2002;
const TEST_WAIT: Duration = Duration::from_secs(5);

fn sample_hit() -> ClientHit {
    ClientHit {
        x: 120,
        y: 80,
        width: 380,
        height: 559,
    }
}

fn sample_click(client_x: i32) -> PassiveClick {
    PassiveClick {
        target: TARGET,
        foreground: FOREGROUND,
        client_x,
        client_y: 80,
        client_width: 380,
        client_height: 559,
        shift: false,
        ctrl: false,
        alt: false,
    }
}

fn no_mods() -> Modifiers {
    Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
    }
}

fn pt(x: i32, y: i32) -> CursorPoint {
    CursorPoint { x, y }
}

fn beat(callback_seq: u64, x: i32, y: i32) -> HookHeartbeat {
    HookHeartbeat {
        callback_seq,
        cursor: Some(pt(x, y)),
    }
}

fn down(screen_x: i32, screen_y: i32) -> MouseInput {
    MouseInput::LeftDown {
        injected: false,
        screen_x,
        screen_y,
        hit: Some(sample_hit()),
        foreground: FOREGROUND,
        foreground_is_target: false,
        should_protect: true,
    }
}

fn up(screen_x: i32, screen_y: i32, modifiers: Modifiers) -> MouseInput {
    MouseInput::LeftUp {
        injected: false,
        screen_x,
        screen_y,
        modifiers,
    }
}

fn arm_and_commit(
    controller: &mut HookController,
    target: isize,
    mode: ArmMode,
    thread_alive: bool,
    heartbeat: HookHeartbeat,
    now: Instant,
) -> ArmPlan {
    let plan = controller.plan_arm(target, mode, thread_alive, heartbeat, now);
    if let ArmPlan::Spawn { generation, .. } = plan {
        controller.commit_spawn(generation, target, heartbeat, now);
    }
    plan
}

struct DropSignal(mpsc::Sender<()>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

#[test]
fn pure_state_transitions_pair_swallowed_down_and_reset_on_lost_up() {
    let t0 = Instant::now();
    let (phase, gen1, plan) = transition_plan_arm(
        HookPhase::Idle,
        0,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );
    assert_eq!(gen1, 1);
    assert_eq!(
        plan,
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );
    let phase = transition_commit_spawn(phase, 1, TARGET, beat(0, 300, 300), t0);

    let (phase, outcome) = transition_mouse_event(phase, 1, down(300, 300), 1);
    assert_eq!(outcome, MouseOutcome::SwallowDown);

    let (draining, disarm_plan) =
        transition_disarm(phase, beat(1, 300, 300), t0 + Duration::from_millis(50));
    assert_eq!(disarm_plan, DisarmPlan::WaitForUp);

    let (idle_from_up, up_outcome) =
        transition_mouse_event(draining, 1, up(300, 300, no_mods()), 2);
    assert_eq!(idle_from_up, HookPhase::Idle);
    assert_eq!(
        up_outcome,
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: true,
        }
    );

    let (idle_from_down, down_outcome) = transition_mouse_event(
        draining,
        1,
        MouseInput::LeftDown {
            injected: false,
            screen_x: 600,
            screen_y: 600,
            hit: None,
            foreground: FOREGROUND,
            foreground_is_target: false,
            should_protect: false,
        },
        2,
    );
    assert_eq!(idle_from_down, HookPhase::Idle);
    assert_eq!(down_outcome, MouseOutcome::PassThroughQuit);
}

#[test]
fn draining_swallows_up_after_1300ms_3000ms_and_long_stationary_holds() {
    for hold_ms in [1300u64, 3000u64, 15_000u64] {
        let t0 = Instant::now();
        let mut controller = HookController::new();
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            false,
            beat(0, 300, 300),
            t0,
        );
        assert_eq!(
            controller.handle_mouse_event(1, down(300, 300), 1),
            MouseOutcome::SwallowDown
        );
        let disarm_at = t0 + Duration::from_millis(40);
        assert_eq!(
            controller.disarm(beat(1, 300, 300), disarm_at),
            DisarmPlan::WaitForUp
        );
        assert!(controller.is_draining(1));

        let steps = (hold_ms / 500) as u32;
        for step in 1..=steps {
            let poll_at = disarm_at + DRAIN_POLL_INTERVAL * step;
            assert_eq!(
                controller.poll_drain(1, beat(1, 300, 300), poll_at),
                DrainPollOutcome::KeepWaiting
            );
            assert!(controller.is_draining(1));
        }

        assert_eq!(
            controller.handle_mouse_event(1, up(300, 300, no_mods()), 2),
            MouseOutcome::SwallowUp {
                emit: None,
                quit_hook: true,
            }
        );
        assert!(controller.is_idle());
    }
}

#[test]
fn draining_keeps_waiting_while_cursor_moves_with_live_hook_callbacks() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );
    let disarm_at = t0 + Duration::from_millis(40);
    assert_eq!(
        controller.disarm(beat(1, 300, 300), disarm_at),
        DisarmPlan::WaitForUp
    );

    for step in 1..=10u32 {
        let poll_at = disarm_at + DRAIN_POLL_INTERVAL * step;
        let moved = beat(1 + u64::from(step), 300 + (step as i32) * 12, 300 + (step as i32) * 5);
        assert_eq!(
            controller.poll_drain(1, moved, poll_at),
            DrainPollOutcome::KeepWaiting
        );
        assert!(controller.is_draining(1));
    }

    assert_eq!(
        controller.poll_drain(1, beat(11, 420, 350), disarm_at + Duration::from_secs(12)),
        DrainPollOutcome::KeepWaiting
    );
    assert_eq!(
        controller.handle_mouse_event(1, up(420, 350, no_mods()), 12),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: true,
        }
    );
    assert!(controller.is_idle());
}

#[test]
fn draining_exits_when_cursor_moves_without_hook_callbacks_after_grace() {
    let t0 = Instant::now();
    let (phase, _, _) = transition_plan_arm(
        HookPhase::Idle,
        0,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );
    let phase = transition_commit_spawn(phase, 1, TARGET, beat(0, 300, 300), t0);
    let (phase, _) = transition_mouse_event(phase, 1, down(300, 300), 1);
    let disarm_at = t0 + Duration::from_millis(50);
    let (draining, _) = transition_disarm(phase, beat(1, 300, 300), disarm_at);

    let first_poll = disarm_at + DRAIN_POLL_INTERVAL;
    let (observed_silent_move, first_outcome) =
        transition_drain_poll(draining, 1, beat(1, 340, 310), first_poll);
    assert_eq!(first_outcome, DrainPollOutcome::KeepWaiting);

    let (swallowed_phase, in_flight_up) =
        transition_mouse_event(observed_silent_move, 1, up(340, 310, no_mods()), 2);
    assert_eq!(swallowed_phase, HookPhase::Idle);
    assert_eq!(
        in_flight_up,
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: true,
        }
    );

    let (recovered_live, live_outcome) = transition_drain_poll(
        observed_silent_move,
        1,
        beat(2, 345, 312),
        first_poll + Duration::from_millis(200),
    );
    assert_eq!(live_outcome, DrainPollOutcome::KeepWaiting);
    let (_, still_live_later) = transition_drain_poll(
        recovered_live,
        1,
        beat(2, 345, 312),
        first_poll + Duration::from_secs(5),
    );
    assert_eq!(still_live_later, DrainPollOutcome::KeepWaiting);

    let (still_waiting, before_grace) = transition_drain_poll(
        observed_silent_move,
        1,
        beat(1, 340, 310),
        first_poll + HOOK_DEAD_GRACE - Duration::from_millis(1),
    );
    assert_eq!(before_grace, DrainPollOutcome::KeepWaiting);

    let (idle_phase, after_grace) = transition_drain_poll(
        still_waiting,
        1,
        beat(1, 340, 310),
        first_poll + HOOK_DEAD_GRACE,
    );
    assert_eq!(idle_phase, HookPhase::Idle);
    assert_eq!(after_grace, DrainPollOutcome::QuitHook);

    let (_, gen2, next_arm) = transition_plan_arm(
        idle_phase,
        1,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(1, 340, 310),
        first_poll + HOOK_DEAD_GRACE + Duration::from_millis(10),
    );
    assert_eq!(gen2, 2);
    assert_eq!(
        next_arm,
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: false,
        }
    );
}

#[test]
fn arm_reinstall_always_spawns_and_recovers_silently_unhooked_hook_even_without_cursor_move() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            false,
            beat(0, 300, 300),
            t0,
        ),
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false,
        }
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );

    let t1 = t0 + Duration::from_secs(2);
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            true,
            beat(1, 300, 300),
            t1,
        ),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true,
        }
    );
    assert_eq!(controller.active_generation(), 2);
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(2, down(300, 300), 2),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.handle_mouse_event(2, up(300, 300, no_mods()), 3),
        MouseOutcome::SwallowUp {
            emit: Some(sample_click(120)),
            quit_hook: false,
        }
    );
    assert!(!controller.has_pending_down());

    let t2 = t1 + Duration::from_secs(1);
    assert_eq!(
        controller.handle_mouse_event(2, down(300, 300), 4),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(4, 300, 300), t2 + Duration::from_millis(20)),
        DisarmPlan::WaitForUp
    );
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            true,
            beat(4, 300, 300),
            t2 + Duration::from_millis(500),
        ),
        ArmPlan::Spawn {
            generation: 3,
            quit_previous: true,
        }
    );
    assert_eq!(
        controller.handle_mouse_event(3, up(300, 300, no_mods()), 5),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: false,
        }
    );

    let t3 = t2 + Duration::from_secs(2);
    assert_eq!(
        controller.handle_mouse_event(3, down(300, 300), 6),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(6, 300, 300), t3 + Duration::from_millis(20)),
        DisarmPlan::WaitForUp
    );
    assert_eq!(
        controller.poll_drain(3, beat(6, 420, 420), t3 + Duration::from_millis(500)),
        DrainPollOutcome::KeepWaiting
    );
    let dead_at = t3 + Duration::from_millis(500) + HOOK_DEAD_GRACE;
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            true,
            beat(6, 420, 420),
            dead_at,
        ),
        ArmPlan::Spawn {
            generation: 4,
            quit_previous: true,
        }
    );
    assert!(!controller.has_pending_down());
}

#[test]
fn arm_reuse_spawns_fresh_hook_when_liveness_proves_hook_dead() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );

    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reuse,
            true,
            beat(1, 350, 310),
            t0 + Duration::from_millis(100),
        ),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: false,
        }
    );
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reuse,
            true,
            beat(1, 350, 310),
            t0 + Duration::from_millis(100) + HOOK_DEAD_GRACE,
        ),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true,
        }
    );
    assert_eq!(controller.active_generation(), 2);
    assert!(!controller.has_pending_down());
}

#[test]
fn zero_gap_spawn_preserves_old_hook_on_failure_and_respects_inflight_up() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(1, 300, 300), t0 + Duration::from_millis(30)),
        DisarmPlan::WaitForUp
    );

    assert_eq!(
        controller.plan_arm(
            TARGET,
            ArmMode::Reinstall,
            true,
            beat(1, 300, 300),
            t0 + Duration::from_millis(100),
        ),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true,
        }
    );
    assert_eq!(controller.active_generation(), 1);
    assert!(controller.is_draining(1));

    assert_eq!(
        controller.handle_mouse_event(1, up(300, 300, no_mods()), 2),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: true,
        }
    );
    assert!(controller.is_idle());

    controller.commit_spawn(
        2,
        TARGET,
        beat(2, 300, 300),
        t0 + Duration::from_millis(105),
    );
    assert_eq!(controller.active_generation(), 2);
    assert!(!controller.has_pending_down());
}

#[test]
fn disarm_quits_immediately_when_hook_already_proven_dead() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reuse,
            true,
            beat(1, 410, 410),
            t0 + Duration::from_millis(100),
        ),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: false,
        }
    );
    assert_eq!(
        controller.disarm(
            beat(1, 410, 410),
            t0 + Duration::from_millis(100) + HOOK_DEAD_GRACE,
        ),
        DisarmPlan::QuitImmediately
    );
    assert!(controller.is_idle());
}

#[test]
fn observe_liveness_handles_missing_cursor_and_initializes_baseline() {
    let t0 = Instant::now();
    let initial = HookLiveness::new(HookHeartbeat {
        callback_seq: 5,
        cursor: None,
    });
    let still_none = observe_liveness(
        initial,
        HookHeartbeat {
            callback_seq: 5,
            cursor: None,
        },
        t0 + Duration::from_secs(10),
    );
    assert!(!still_none.dead);

    let with_baseline = observe_liveness(still_none, beat(5, 100, 100), t0 + Duration::from_secs(11));
    assert!(!with_baseline.dead);
    assert_eq!(with_baseline.last_cursor, Some(pt(100, 100)));
    assert_eq!(with_baseline.silent_move_since, None);
}

#[test]
fn drain_poll_stops_timer_after_rearm_and_quits_stale_or_idle_generation() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 100, 100),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(100, 100), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(1, 100, 100), t0 + Duration::from_millis(50)),
        DisarmPlan::WaitForUp
    );
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET_2,
            ArmMode::Reuse,
            true,
            beat(1, 100, 100),
            t0 + Duration::from_millis(100),
        ),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: true,
        }
    );
    assert_eq!(
        controller.poll_drain(1, beat(1, 100, 100), t0 + Duration::from_millis(600)),
        DrainPollOutcome::StopTimer
    );
    assert_eq!(
        controller.poll_drain(999, beat(1, 100, 100), t0 + Duration::from_millis(600)),
        DrainPollOutcome::QuitHook
    );
    assert_eq!(
        controller.handle_mouse_event(1, up(100, 100, no_mods()), 2),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: false,
        }
    );
    assert_eq!(
        controller.disarm(beat(2, 100, 100), t0 + Duration::from_millis(800)),
        DisarmPlan::QuitImmediately
    );
    assert_eq!(
        controller.poll_drain(1, beat(2, 100, 100), t0 + Duration::from_millis(900)),
        DrainPollOutcome::QuitHook
    );
}

#[test]
fn repeated_arm_reuses_live_hook_without_spawning_a_second_hook() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    let first = arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reuse,
        false,
        beat(0, 10, 10),
        t0,
    );
    assert_eq!(
        first,
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );

    let second = arm_and_commit(
        &mut controller,
        TARGET_2,
        ArmMode::Reuse,
        true,
        beat(0, 10, 10),
        t0,
    );
    assert_eq!(
        second,
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: false,
        }
    );
    assert_eq!(controller.active_generation(), 1);
    assert_eq!(controller.armed_target(), TARGET_2);
}

#[test]
fn arm_reinstalls_when_thread_died_or_popup_reopens() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            false,
            beat(0, 10, 10),
            t0,
        ),
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );

    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reinstall,
            true,
            beat(0, 10, 10),
            t0,
        ),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true
        }
    );
    assert_eq!(controller.active_generation(), 2);

    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET,
            ArmMode::Reuse,
            false,
            beat(0, 10, 10),
            t0,
        ),
        ArmPlan::Spawn {
            generation: 3,
            quit_previous: false
        }
    );
    assert_eq!(controller.active_generation(), 3);
}

#[test]
fn click_is_emitted_on_up_only_when_within_threshold_and_supports_long_hold() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 500, 400),
        t0,
    );

    assert_eq!(
        controller.handle_mouse_event(1, down(500, 400), 1),
        MouseOutcome::SwallowDown
    );
    assert!(controller.has_pending_down());

    let mods = Modifiers {
        shift: true,
        ctrl: false,
        alt: true,
    };
    assert_eq!(
        controller.handle_mouse_event(
            1,
            up(
                500 + CLICK_MOVE_THRESHOLD_PX,
                400 - CLICK_MOVE_THRESHOLD_PX,
                mods
            ),
            2,
        ),
        MouseOutcome::SwallowUp {
            emit: Some(PassiveClick {
                target: TARGET,
                foreground: FOREGROUND,
                client_x: 120,
                client_y: 80,
                client_width: 380,
                client_height: 559,
                shift: true,
                ctrl: false,
                alt: true,
            }),
            quit_hook: false,
        }
    );
    assert!(!controller.has_pending_down());
}

#[test]
fn movement_beyond_threshold_swallows_up_without_emitting_click() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 500, 400),
        t0,
    );

    assert_eq!(
        controller.handle_mouse_event(1, down(500, 400), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            up(500 + CLICK_MOVE_THRESHOLD_PX + 1, 400, no_mods()),
            2,
        ),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: false,
        }
    );
    assert!(!controller.has_pending_down());
    assert!(within_click_threshold(10, 20, 16, 14));
    assert!(!within_click_threshold(10, 20, 17, 20));
    assert!(!within_click_threshold(10, 20, 10, 27));
}

#[test]
fn disarm_between_down_and_up_drains_and_swallows_matching_up_before_quitting() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(1, 300, 300), t0 + Duration::from_millis(20)),
        DisarmPlan::WaitForUp
    );
    assert_eq!(
        controller.disarm(beat(1, 300, 300), t0 + Duration::from_millis(30)),
        DisarmPlan::WaitForUp
    );
    assert_eq!(controller.armed_target(), 0);
    assert_eq!(controller.active_generation(), 1);
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: true,
                screen_x: 305,
                screen_y: 305,
                hit: None,
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: false,
            },
            2,
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftUp {
                injected: true,
                screen_x: 300,
                screen_y: 300,
                modifiers: no_mods(),
            },
            3,
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(999, down(305, 305), 4),
        MouseOutcome::PassThrough
    );
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(1, up(300, 300, no_mods()), 5),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: true,
        }
    );
    assert!(controller.is_idle());
    assert_eq!(controller.active_generation(), 0);
    assert!(!controller.has_pending_down());
}

#[test]
fn draining_resets_and_quits_on_next_real_left_down_so_following_click_is_never_swallowed() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 200, 200),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(200, 200), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(1, 200, 200), t0 + Duration::from_millis(20)),
        DisarmPlan::WaitForUp
    );

    let next_down = MouseInput::LeftDown {
        injected: false,
        screen_x: 500,
        screen_y: 500,
        hit: None,
        foreground: FOREGROUND,
        foreground_is_target: false,
        should_protect: false,
    };
    assert_eq!(
        controller.handle_mouse_event(1, next_down, 2),
        MouseOutcome::PassThroughQuit
    );
    assert!(controller.is_idle());
    assert_eq!(controller.active_generation(), 0);
    assert!(!controller.has_pending_down());
    assert_eq!(
        controller.handle_mouse_event(1, up(500, 500, no_mods()), 3),
        MouseOutcome::PassThrough
    );
}

#[test]
fn rearm_during_drain_keeps_pairing_swallows_cancelled_up_on_reuse_and_reinstall() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 100, 100),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(100, 100), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.disarm(beat(1, 100, 100), t0 + Duration::from_millis(20)),
        DisarmPlan::WaitForUp
    );

    assert_eq!(
        arm_and_commit(
            &mut controller,
            TARGET_2,
            ArmMode::Reinstall,
            true,
            beat(1, 100, 100),
            t0 + Duration::from_millis(50),
        ),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true,
        }
    );
    assert_eq!(
        controller.handle_mouse_event(2, up(100, 100, no_mods()), 2),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: false,
        }
    );
    assert!(!controller.has_pending_down());
}

#[test]
fn ordinary_injected_outside_unmatched_and_stale_events_pass_through() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 10, 10),
        t0,
    );

    assert_eq!(
        controller.handle_mouse_event(1, up(10, 10, no_mods()), 1),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: true,
                screen_x: 10,
                screen_y: 10,
                hit: Some(sample_hit()),
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: true,
            },
            2,
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: false,
                screen_x: 10,
                screen_y: 10,
                hit: Some(sample_hit()),
                foreground: TARGET,
                foreground_is_target: true,
                should_protect: true,
            },
            3,
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: false,
                screen_x: 10,
                screen_y: 10,
                hit: Some(sample_hit()),
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: false,
            },
            4,
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: false,
                screen_x: 10,
                screen_y: 10,
                hit: None,
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: true,
            },
            5,
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(999, down(10, 10), 6),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.disarm(beat(6, 10, 10), t0),
        DisarmPlan::QuitImmediately
    );
    assert_eq!(controller.disarm(beat(6, 10, 10), t0), DisarmPlan::Noop);
}

#[test]
fn non_swallowed_left_down_clears_stale_pending_down() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 400, 300),
        t0,
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(400, 300), 1),
        MouseOutcome::SwallowDown
    );
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: true,
                screen_x: 402,
                screen_y: 302,
                hit: None,
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: false,
            },
            2,
        ),
        MouseOutcome::PassThrough
    );
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: false,
                screen_x: 402,
                screen_y: 302,
                hit: None,
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: true,
            },
            3,
        ),
        MouseOutcome::PassThrough
    );
    assert!(!controller.has_pending_down());
    assert_eq!(
        controller.handle_mouse_event(1, up(402, 302, no_mods()), 4),
        MouseOutcome::PassThrough
    );
}

#[test]
fn new_swallowed_down_replaces_lost_up() {
    let t0 = Instant::now();
    let mut controller = HookController::new();
    arm_and_commit(
        &mut controller,
        TARGET,
        ArmMode::Reinstall,
        false,
        beat(0, 300, 300),
        t0,
    );

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), 1),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.handle_mouse_event(1, down(340, 340), 2),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.handle_mouse_event(1, up(340, 340, no_mods()), 3),
        MouseOutcome::SwallowUp {
            emit: Some(PassiveClick {
                target: TARGET,
                foreground: FOREGROUND,
                client_x: 120,
                client_y: 80,
                client_width: 380,
                client_height: 559,
                shift: false,
                ctrl: false,
                alt: false,
            }),
            quit_hook: false,
        }
    );
    assert!(!controller.has_pending_down());
}

#[test]
fn dispatcher_survives_handler_panic_and_rebuilds_after_dead_worker() {
    let dispatcher = ClickDispatcher::new();
    let calls = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = mpsc::channel();

    let calls_for_handler = Arc::clone(&calls);
    let panicking_handler = Arc::new(move |click: PassiveClick| {
        if calls_for_handler.fetch_add(1, Ordering::SeqCst) == 0 {
            panic!("simulated passive click handler panic");
        }
        let _ = tx.send(click);
    });
    dispatcher.ensure(1, panicking_handler).unwrap();
    assert!(dispatcher.dispatch(sample_click(11)));
    assert!(dispatcher.dispatch(sample_click(22)));
    assert_eq!(rx.recv_timeout(TEST_WAIT).unwrap(), sample_click(22));

    let (rebuilt_tx, rebuilt_rx) = mpsc::channel();
    let rebuilt_handler = Arc::new(move |click: PassiveClick| {
        let _ = rebuilt_tx.send(click);
    });
    dispatcher.inject_dead_worker_for_test(2, rebuilt_handler, true);
    assert!(dispatcher.dispatch(sample_click(33)));
    assert_eq!(rebuilt_rx.recv_timeout(TEST_WAIT).unwrap(), sample_click(33));
    assert!(dispatcher.dispatch(sample_click(44)));
    assert_eq!(rebuilt_rx.recv_timeout(TEST_WAIT).unwrap(), sample_click(44));

    let (rearmed_tx, rearmed_rx) = mpsc::channel();
    let rearmed_handler: ClickHandler = Arc::new(move |click: PassiveClick| {
        let _ = rearmed_tx.send(click);
    });
    dispatcher.inject_dead_worker_for_test(3, Arc::clone(&rearmed_handler), false);
    dispatcher.ensure(4, rearmed_handler).unwrap();
    assert!(dispatcher.dispatch(sample_click(55)));
    assert_eq!(rearmed_rx.recv_timeout(TEST_WAIT).unwrap(), sample_click(55));
    dispatcher.clear();
}

#[test]
fn dispatcher_blocks_on_lock_instead_of_dropping_click() {
    let dispatcher = Arc::new(ClickDispatcher::new());
    let (click_tx, click_rx) = mpsc::channel();
    dispatcher
        .ensure(
            1,
            Arc::new(move |click: PassiveClick| {
                let _ = click_tx.send(click);
            }),
        )
        .unwrap();

    let (started_tx, started_rx) = mpsc::channel();
    let (done_tx, done_rx) = mpsc::channel();
    let dispatcher_for_thread = Arc::clone(&dispatcher);
    let sender = dispatcher.hold_lock_for_test(|| {
        let handle = thread::spawn(move || {
            let _ = started_tx.send(());
            let sent = dispatcher_for_thread.dispatch(sample_click(77));
            let _ = done_tx.send(sent);
        });
        started_rx.recv_timeout(TEST_WAIT).unwrap();
        thread::yield_now();
        assert!(done_rx.try_recv().is_err());
        handle
    });

    assert!(done_rx.recv_timeout(TEST_WAIT).unwrap());
    sender.join().unwrap();
    assert_eq!(click_rx.recv_timeout(TEST_WAIT).unwrap(), sample_click(77));
    dispatcher.clear();
}

#[test]
fn disarm_drops_queued_undispatched_clicks() {
    let dispatcher = ClickDispatcher::new();
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (dropped_tx, dropped_rx) = mpsc::channel();
    let received = Arc::new(Mutex::new(Vec::new()));

    let release_rx = Mutex::new(release_rx);
    let received_for_handler = Arc::clone(&received);
    let drop_signal = DropSignal(dropped_tx);
    dispatcher
        .ensure(
            1,
            Arc::new(move |click: PassiveClick| {
                let _keep_alive = &drop_signal;
                let count = {
                    let mut list = received_for_handler.lock().unwrap();
                    list.push(click.client_x);
                    list.len()
                };
                if count == 1 {
                    let _ = started_tx.send(());
                    let _ = release_rx.lock().unwrap().recv();
                }
            }),
        )
        .unwrap();

    assert!(dispatcher.dispatch(sample_click(101)));
    started_rx.recv_timeout(TEST_WAIT).unwrap();

    assert!(dispatcher.dispatch(sample_click(102)));
    assert!(dispatcher.dispatch(sample_click(103)));
    dispatcher.clear();

    release_tx.send(()).unwrap();
    dropped_rx.recv_timeout(TEST_WAIT).unwrap();
    assert_eq!(*received.lock().unwrap(), vec![101]);
}
