use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use super::{
    is_rpc_disconnect_hresult, run_reconnect_loop, BackoffPolicy, ManagerSlot, ReconnectBackoff,
    RetryDecision, WatchOutcome, EVENT_MAX_CONSECUTIVE_RETRIES, EVENT_WATCHER_POLICY,
    INITIAL_BACKOFF, MANAGER_POLICY, MAX_BACKOFF, STABLE_CONNECTION_RESET,
};

#[test]
fn rpc_and_service_disconnect_hresults_are_recognized_and_ordinary_errors_are_not() {
    for code in [
        0x8001_0108u32,
        0x8007_06BA,
        0x8007_06BE,
        0x8007_06BF,
        0x8001_0105,
        0x8001_0007,
        0x8001_0012,
        0x8007_0426,
        0x8007_045B,
        0x8000_0013,
        0x8004_01FD,
    ] {
        assert!(is_rpc_disconnect_hresult(code as i32), "0x{code:08X}");
    }
    for non_disconnect in [0x0000_0000u32, 0x8000_4005, 0x8007_0005, 0x8007_0057] {
        assert!(
            !is_rpc_disconnect_hresult(non_disconnect as i32),
            "0x{non_disconnect:08X}"
        );
    }
}

#[test]
fn exponential_backoff_doubles_to_the_cap_and_stops_at_max_attempts() {
    let mut backoff = ReconnectBackoff::new(EVENT_WATCHER_POLICY);
    let mut now = Instant::now();
    let expected = [1, 2, 4, 8, 16, 32, 60, 60];
    assert_eq!(expected.len() as u32, EVENT_MAX_CONSECUTIVE_RETRIES);
    for (index, seconds) in expected.iter().enumerate() {
        let decision = backoff.on_failure(now);
        let delay = Duration::from_secs(*seconds);
        assert_eq!(
            decision,
            RetryDecision::RetryAfter {
                attempt: (index + 1) as u32,
                delay,
            }
        );
        assert!(backoff.is_cooling_down(now + delay - Duration::from_millis(1)));
        assert!(!backoff.is_cooling_down(now + delay));
        now += delay;
    }
    assert_eq!(
        backoff.on_failure(now),
        RetryDecision::Exhausted {
            attempts: EVENT_MAX_CONSECUTIVE_RETRIES,
        }
    );
}

#[test]
fn only_a_stable_connection_resets_the_backoff_counter() {
    let mut backoff = ReconnectBackoff::new(EVENT_WATCHER_POLICY);
    let t0 = Instant::now();
    assert_eq!(
        backoff.on_failure(t0),
        RetryDecision::RetryAfter {
            attempt: 1,
            delay: INITIAL_BACKOFF,
        }
    );
    backoff.on_connected(t0 + Duration::from_secs(1));
    assert_eq!(
        backoff.on_failure(t0 + Duration::from_secs(5)),
        RetryDecision::RetryAfter {
            attempt: 2,
            delay: Duration::from_secs(2),
        }
    );

    backoff.on_connected(t0 + Duration::from_secs(10));
    assert_eq!(
        backoff.on_failure(t0 + Duration::from_secs(10) + STABLE_CONNECTION_RESET),
        RetryDecision::RetryAfter {
            attempt: 1,
            delay: INITIAL_BACKOFF,
        }
    );
}

#[test]
fn manager_slot_clears_stale_handle_and_backs_off_without_spinning() {
    let mut slot: ManagerSlot<u32> = ManagerSlot::new(MANAGER_POLICY);
    let t0 = Instant::now();
    let mut connects = 0u32;

    let first = slot
        .get_or_connect(t0, || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        })
        .unwrap();
    assert_eq!(first, 1);

    let cached = slot
        .get_or_connect(t0 + Duration::from_millis(100), || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        })
        .unwrap();
    assert_eq!(cached, 1);
    assert_eq!(connects, 1);

    assert!(slot.invalidate(t0 + Duration::from_millis(200)));
    let second = slot
        .get_or_connect(t0 + Duration::from_millis(200), || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        })
        .unwrap();
    assert_eq!(second, 2);

    assert!(!slot.invalidate(t0 + Duration::from_millis(210)));
    assert_eq!(
        slot.get_or_connect(t0 + Duration::from_millis(500), || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        }),
        Err("cooling")
    );
    assert_eq!(connects, 2);

    let after_1s = t0 + Duration::from_millis(210) + INITIAL_BACKOFF;
    assert_eq!(
        slot.get_or_connect(after_1s, || "cooling", || {
            connects += 1;
            Err::<u32, &str>("rpc unavailable")
        }),
        Err("rpc unavailable")
    );
    assert_eq!(connects, 3);
    assert_eq!(
        slot.get_or_connect(after_1s + Duration::from_secs(1), || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        }),
        Err("cooling")
    );

    let after_2s = after_1s + Duration::from_secs(2);
    let recovered = slot
        .get_or_connect(after_2s, || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        })
        .unwrap();
    assert_eq!(recovered, 4);

    assert!(slot.invalidate(after_2s + STABLE_CONNECTION_RESET));
    let after_stable_disconnect = slot
        .get_or_connect(after_2s + STABLE_CONNECTION_RESET, || "cooling", || {
            connects += 1;
            Ok::<u32, &str>(connects)
        })
        .unwrap();
    assert_eq!(after_stable_disconnect, 5);
}

#[test]
fn reconnect_loop_backs_off_then_recovers_and_stops_on_signal_or_exhaustion() {
    let clock = Cell::new(Instant::now());
    let mut delays = Vec::new();
    let mut runs = Vec::new();
    let mut exhausted = None;
    let policy = BackoffPolicy {
        initial: INITIAL_BACKOFF,
        max_delay: MAX_BACKOFF,
        max_attempts: Some(3),
        stable_reset: STABLE_CONNECTION_RESET,
    };

    run_reconnect_loop(
        policy,
        |attempt| {
            runs.push(attempt);
            if runs.len() <= 2 {
                WatchOutcome::Disconnected {
                    reason: "0x800706BA".into(),
                    connected_at: None,
                }
            } else if runs.len() == 3 {
                let start = clock.get();
                clock.set(start + STABLE_CONNECTION_RESET);
                WatchOutcome::Disconnected {
                    reason: "0x80010108".into(),
                    connected_at: Some(start),
                }
            } else {
                WatchOutcome::Stopped
            }
        },
        |delay| {
            delays.push(delay);
            clock.set(clock.get() + delay);
            false
        },
        || clock.get(),
        |_, _, _| {},
        |attempts, _| exhausted = Some(attempts),
    );
    assert_eq!(runs, vec![0, 1, 2, 1]);
    assert_eq!(
        delays,
        vec![
            Duration::from_secs(1),
            Duration::from_secs(2),
            Duration::from_secs(1),
        ]
    );
    assert_eq!(exhausted, None);

    let mut stop_delays = Vec::new();
    let mut stop_runs = 0u32;
    run_reconnect_loop(
        policy,
        |_| {
            stop_runs += 1;
            WatchOutcome::Disconnected {
                reason: "down".into(),
                connected_at: None,
            }
        },
        |delay| {
            stop_delays.push(delay);
            true
        },
        || clock.get(),
        |_, _, _| {},
        |_, _| panic!("stop signal must exit before exhaustion"),
    );
    assert_eq!(stop_runs, 1);
    assert_eq!(stop_delays, vec![Duration::from_secs(1)]);

    let mut exhaust_delays = Vec::new();
    run_reconnect_loop(
        policy,
        |_| WatchOutcome::Disconnected {
            reason: "down".into(),
            connected_at: None,
        },
        |delay| {
            exhaust_delays.push(delay);
            clock.set(clock.get() + delay);
            false
        },
        || clock.get(),
        |_, _, _| {},
        |attempts, _| exhausted = Some(attempts),
    );
    assert_eq!(
        exhaust_delays,
        vec![
            Duration::from_secs(1),
            Duration::from_secs(2),
            Duration::from_secs(4),
        ]
    );
    assert_eq!(exhausted, Some(3));
}
