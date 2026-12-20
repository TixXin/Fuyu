use std::time::{Duration, Instant};

use super::state::{
    within_click_threshold, ArmMode, ArmPlan, ClientHit, DisarmPlan, HookController, Modifiers,
    MouseInput, MouseOutcome, PassiveClick, CLICK_MOVE_THRESHOLD_PX, DRAIN_TIMEOUT,
};

const TARGET: isize = 0x1001;
const TARGET_2: isize = 0x1002;
const FOREGROUND: isize = 0x2002;

fn sample_hit() -> ClientHit {
    ClientHit {
        x: 120,
        y: 80,
        width: 380,
        height: 559,
    }
}

fn no_mods() -> Modifiers {
    Modifiers {
        shift: false,
        ctrl: false,
        alt: false,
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

#[test]
fn repeated_arm_reuses_live_hook_without_spawning_a_second_hook() {
    let mut controller = HookController::new();
    let first = controller.arm(TARGET, ArmMode::Reuse, false);
    assert_eq!(
        first,
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );

    let second = controller.arm(TARGET_2, ArmMode::Reuse, true);
    assert_eq!(
        second,
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: false
        }
    );
    assert_eq!(controller.active_generation(), 1);
    assert_eq!(controller.armed_target(), TARGET_2);
}

#[test]
fn arm_reinstalls_when_thread_died_or_popup_reopens() {
    let mut controller = HookController::new();
    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, false),
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );

    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, true),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true
        }
    );
    assert_eq!(controller.active_generation(), 2);

    assert_eq!(
        controller.arm(TARGET, ArmMode::Reuse, false),
        ArmPlan::Spawn {
            generation: 3,
            quit_previous: false
        }
    );
    assert_eq!(controller.active_generation(), 3);
}

#[test]
fn click_is_emitted_on_up_only_when_within_threshold_and_carries_target_hwnd() {
    let mut controller = HookController::new();
    controller.arm(TARGET, ArmMode::Reinstall, false);

    assert_eq!(
        controller.handle_mouse_event(1, down(500, 400)),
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
            up(500 + CLICK_MOVE_THRESHOLD_PX, 400 - CLICK_MOVE_THRESHOLD_PX, mods)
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
            reinstall_hook: false,
        }
    );
    assert!(!controller.has_pending_down());
}

#[test]
fn movement_beyond_threshold_swallows_up_without_emitting_click() {
    let mut controller = HookController::new();
    controller.arm(TARGET, ArmMode::Reinstall, false);

    assert_eq!(
        controller.handle_mouse_event(1, down(500, 400)),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            up(500 + CLICK_MOVE_THRESHOLD_PX + 1, 400, no_mods())
        ),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: false,
            reinstall_hook: false,
        }
    );
    assert!(!controller.has_pending_down());
    assert!(within_click_threshold(10, 20, 16, 14));
    assert!(!within_click_threshold(10, 20, 17, 20));
    assert!(!within_click_threshold(10, 20, 10, 27));
}

#[test]
fn disarm_between_down_and_up_drains_and_swallows_matching_up_before_quitting() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false);

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300)),
        MouseOutcome::SwallowDown
    );
    assert_eq!(controller.disarm(t0), DisarmPlan::WaitForUp);
    assert_eq!(controller.armed_target(), 0);
    assert_eq!(controller.active_generation(), 1);
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(1, down(305, 305)),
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
            }
        ),
        MouseOutcome::PassThrough
    );
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(1, up(300, 300, no_mods())),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: true,
            reinstall_hook: false,
        }
    );
    assert!(controller.is_idle());
    assert_eq!(controller.active_generation(), 0);
    assert!(!controller.has_pending_down());
}

#[test]
fn draining_exits_after_monotonic_timeout_when_up_never_arrives() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false);
    assert_eq!(
        controller.handle_mouse_event(1, down(200, 200)),
        MouseOutcome::SwallowDown
    );
    assert_eq!(controller.disarm(t0), DisarmPlan::WaitForUp);

    let almost = t0 + DRAIN_TIMEOUT - Duration::from_millis(1);
    assert!(!controller.check_timeout(1, almost));
    assert_eq!(
        controller.remaining_drain_timeout(1, almost),
        Some(Duration::from_millis(1))
    );
    assert!(!controller.is_idle());

    let expired = t0 + DRAIN_TIMEOUT;
    assert!(controller.check_timeout(1, expired));
    assert!(controller.is_idle());
    assert_eq!(controller.remaining_drain_timeout(1, expired), None);
    assert_eq!(
        controller.handle_mouse_event(1, up(200, 200, no_mods())),
        MouseOutcome::PassThrough
    );
}

#[test]
fn rearm_during_drain_keeps_pairing_swallows_cancelled_up_and_defers_reinstall() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false);
    assert_eq!(
        controller.handle_mouse_event(1, down(100, 100)),
        MouseOutcome::SwallowDown
    );
    assert_eq!(controller.disarm(t0), DisarmPlan::WaitForUp);

    assert_eq!(
        controller.arm(TARGET_2, ArmMode::Reinstall, true),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: true
        }
    );
    assert_eq!(controller.remaining_drain_timeout(1, t0), None);
    assert_eq!(
        controller.handle_mouse_event(1, up(100, 100, no_mods())),
        MouseOutcome::SwallowUp {
            emit: None,
            quit_hook: false,
            reinstall_hook: true,
        }
    );
    assert!(!controller.has_pending_down());
}

#[test]
fn ordinary_injected_outside_unmatched_and_stale_events_pass_through() {
    let mut controller = HookController::new();
    controller.arm(TARGET, ArmMode::Reinstall, false);

    assert_eq!(
        controller.handle_mouse_event(1, up(10, 10, no_mods())),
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
            }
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
            }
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
            }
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
            }
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(999, down(10, 10)),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.disarm(Instant::now()),
        DisarmPlan::QuitImmediately
    );
    assert_eq!(controller.disarm(Instant::now()), DisarmPlan::Noop);
}
