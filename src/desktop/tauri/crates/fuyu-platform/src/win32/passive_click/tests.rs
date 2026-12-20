use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc, Arc, Mutex,
    },
    thread,
    time::{Duration, Instant},
};

use super::state::{
    within_click_threshold, ArmMode, ArmPlan, ClickDispatcher, ClickHandler, ClientHit, DisarmPlan,
    HookController, Modifiers, MouseInput, MouseOutcome, PassiveClick, CLICK_MOVE_THRESHOLD_PX,
    DRAIN_TIMEOUT, PENDING_DOWN_TIMEOUT,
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

struct DropSignal(mpsc::Sender<()>);

impl Drop for DropSignal {
    fn drop(&mut self) {
        let _ = self.0.send(());
    }
}

#[test]
fn repeated_arm_reuses_live_hook_without_spawning_a_second_hook() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    let first = controller.arm(TARGET, ArmMode::Reuse, false, t0);
    assert_eq!(
        first,
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );

    let second = controller.arm(TARGET_2, ArmMode::Reuse, true, t0);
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
    let t0 = Instant::now();
    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, false, t0),
        ArmPlan::Spawn {
            generation: 1,
            quit_previous: false
        }
    );

    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, true, t0),
        ArmPlan::Spawn {
            generation: 2,
            quit_previous: true
        }
    );
    assert_eq!(controller.active_generation(), 2);

    assert_eq!(
        controller.arm(TARGET, ArmMode::Reuse, false, t0),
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
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);

    assert_eq!(
        controller.handle_mouse_event(1, down(500, 400), t0),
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
            up(500 + CLICK_MOVE_THRESHOLD_PX, 400 - CLICK_MOVE_THRESHOLD_PX, mods),
            t0 + Duration::from_millis(50)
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
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);

    assert_eq!(
        controller.handle_mouse_event(1, down(500, 400), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            up(500 + CLICK_MOVE_THRESHOLD_PX + 1, 400, no_mods()),
            t0 + Duration::from_millis(50)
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
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(controller.disarm(t0), DisarmPlan::WaitForUp);
    assert_eq!(controller.armed_target(), 0);
    assert_eq!(controller.active_generation(), 1);
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(1, down(305, 305), t0),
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
            t0
        ),
        MouseOutcome::PassThrough
    );
    assert!(controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(
            1,
            up(300, 300, no_mods()),
            t0 + Duration::from_millis(50)
        ),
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
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);
    assert_eq!(
        controller.handle_mouse_event(1, down(200, 200), t0),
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
        controller.handle_mouse_event(1, up(200, 200, no_mods()), expired),
        MouseOutcome::PassThrough
    );
}

#[test]
fn rearm_during_drain_keeps_pairing_swallows_cancelled_up_and_defers_reinstall() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);
    assert_eq!(
        controller.handle_mouse_event(1, down(100, 100), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(controller.disarm(t0), DisarmPlan::WaitForUp);

    assert_eq!(
        controller.arm(TARGET_2, ArmMode::Reinstall, true, t0),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: true
        }
    );
    assert_eq!(controller.remaining_drain_timeout(1, t0), None);
    assert_eq!(
        controller.handle_mouse_event(
            1,
            up(100, 100, no_mods()),
            t0 + Duration::from_millis(50)
        ),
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
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);

    assert_eq!(
        controller.handle_mouse_event(1, up(10, 10, no_mods()), t0),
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
            t0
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
            t0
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
            t0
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
            t0
        ),
        MouseOutcome::PassThrough
    );
    assert_eq!(
        controller.handle_mouse_event(999, down(10, 10), t0),
        MouseOutcome::PassThrough
    );
    assert_eq!(controller.disarm(t0), DisarmPlan::QuitImmediately);
    assert_eq!(controller.disarm(t0), DisarmPlan::Noop);
}

#[test]
fn non_swallowed_left_down_clears_stale_pending_down_and_flushes_reinstall() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);
    assert_eq!(
        controller.handle_mouse_event(1, down(400, 300), t0),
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
            t0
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
            t0
        ),
        MouseOutcome::PassThrough
    );
    assert!(!controller.has_pending_down());
    assert_eq!(
        controller.handle_mouse_event(1, up(402, 302, no_mods()), t0),
        MouseOutcome::PassThrough
    );

    assert_eq!(
        controller.handle_mouse_event(1, down(410, 310), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, true, t0),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: false,
        }
    );
    assert_eq!(
        controller.handle_mouse_event(
            1,
            MouseInput::LeftDown {
                injected: false,
                screen_x: 410,
                screen_y: 310,
                hit: Some(sample_hit()),
                foreground: FOREGROUND,
                foreground_is_target: false,
                should_protect: false,
            },
            t0
        ),
        MouseOutcome::PassThroughReinstall
    );
    assert!(!controller.has_pending_down());
    assert_eq!(
        controller.handle_mouse_event(1, up(410, 310, no_mods()), t0),
        MouseOutcome::PassThrough
    );
}

#[test]
fn armed_pending_down_expires_after_monotonic_timeout_without_swallowing_up() {
    let mut controller = HookController::new();
    let t0 = Instant::now();
    controller.arm(TARGET, ArmMode::Reinstall, false, t0);

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), t0),
        MouseOutcome::SwallowDown
    );
    let just_before = t0 + PENDING_DOWN_TIMEOUT - Duration::from_millis(1);
    assert!(matches!(
        controller.handle_mouse_event(1, up(300, 300, no_mods()), just_before),
        MouseOutcome::SwallowUp {
            emit: Some(_),
            quit_hook: false,
            reinstall_hook: false,
        }
    ));

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), t0),
        MouseOutcome::SwallowDown
    );
    let expired = t0 + PENDING_DOWN_TIMEOUT;
    assert_eq!(
        controller.handle_mouse_event(1, up(300, 300, no_mods()), expired),
        MouseOutcome::PassThrough
    );
    assert!(!controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, true, t0),
        ArmPlan::Reuse {
            generation: 1,
            cancel_drain: false,
        }
    );
    assert_eq!(
        controller.handle_mouse_event(1, up(300, 300, no_mods()), expired),
        MouseOutcome::PassThroughReinstall
    );
    assert!(!controller.has_pending_down());

    assert_eq!(
        controller.handle_mouse_event(1, down(300, 300), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(controller.disarm(expired), DisarmPlan::QuitImmediately);
    assert!(controller.is_idle());

    controller.arm(TARGET, ArmMode::Reinstall, false, t0);
    assert_eq!(
        controller.handle_mouse_event(2, down(300, 300), t0),
        MouseOutcome::SwallowDown
    );
    assert_eq!(
        controller.arm(TARGET, ArmMode::Reinstall, true, expired),
        ArmPlan::Spawn {
            generation: 3,
            quit_previous: true,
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
