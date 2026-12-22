use std::{
    path::PathBuf,
    process::{Child, Command},
    sync::{mpsc, Arc, Mutex},
    time::{Duration, Instant},
};

use plugin_base::{find_node, overloaded, patience::StartHistory, Containment, Event, HostSpec, HostState, NodeSearch, NodeVersion, Serve, Supervisor, Timing};
use serde_json::{json, Value};

fn node() -> PathBuf {
    match find_node(&NodeSearch::from_env(), NodeVersion(18, 0, 0)) {
        Ok(found) => found.path,
        Err(tried) => panic!("these tests need Node on this machine: {tried:?}"),
    }
}

fn spec(mode: &str) -> HostSpec {
    spec_speaking(mode, 2)
}

fn spec_speaking(mode: &str, protocol: u32) -> HostSpec {
    let script = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/fake-host.mjs");
    HostSpec { program: node(), args: vec![script.into()], env: vec![("FAKE_HOST_MODE".into(), mode.into()), ("FAKE_HOST_PROTOCOL".into(), protocol.to_string().into())], current_dir: None }
}

fn fast() -> Timing {
    Timing {
        ready_within: Duration::from_secs(20),
        ping_every: Duration::from_millis(100),
        ping_timeout: Duration::from_secs(10),
        ping_misses: 3,
        first_backoff: Duration::from_millis(100),
        max_backoff: Duration::from_millis(400),
        healthy_after: Duration::from_secs(60),
        stop_grace: Duration::from_secs(2),
        busy_patience: Duration::from_secs(20),
        stall_backoff: Duration::from_millis(100),
        max_stall_backoff: Duration::from_millis(400),
        stalls_forgotten_after: Duration::from_secs(600),
    }
}

struct Machine {
    slowdown: f64,
    cpu_per_second: Option<f64>,
    reads_per_second: f64,
    since: Instant,
}

impl Machine {
    fn calm() -> Self {
        Self { slowdown: 1.0, cpu_per_second: Some(0.0), reads_per_second: 0.0, since: Instant::now() }
    }

    fn busy(cpu_per_second: f64) -> Self {
        Self { slowdown: 10_000.0, cpu_per_second: Some(cpu_per_second), reads_per_second: 0.0, since: Instant::now() }
    }
}

impl Containment for Machine {
    fn prepare(&self, _command: &mut Command) {}

    fn adopt(&self, _child: &Child) -> Result<Box<dyn Send>, String> {
        Ok(Box::new(()))
    }

    fn cpu_time(&self, _process_id: u32) -> Option<Duration> {
        self.cpu_per_second.map(|rate| self.since.elapsed().mul_f64(rate))
    }

    fn read_operations(&self, _process_id: u32) -> Option<u64> {
        Some((self.since.elapsed().as_secs_f64() * self.reads_per_second) as u64)
    }

    fn slowdown(&self) -> f64 {
        self.slowdown
    }
}

struct Watched {
    supervisor: Supervisor,
    states: mpsc::Receiver<HostState>,
    stderr: Arc<Mutex<Vec<String>>>,
}

fn start(mode: &str, timing: Timing) -> Watched {
    start_serving(spec(mode), timing, None)
}

fn start_serving(spec: HostSpec, timing: Timing, serve: Option<Serve>) -> Watched {
    start_on(Machine::calm(), spec, timing, serve)
}

fn start_on(machine: Machine, spec: HostSpec, timing: Timing, serve: Option<Serve>) -> Watched {
    let (tx, states) = mpsc::channel();
    let stderr = Arc::new(Mutex::new(Vec::new()));
    let lines = stderr.clone();
    let tx = Mutex::new(tx);
    let supervisor = Supervisor::start_serving(move |_| spec.clone(), Arc::new(machine), timing, serve.map(Arc::new), move |event| match event {
        Event::State(state) => {
            let _ = tx.lock().unwrap().send(state);
        }
        Event::Stderr(line) => lines.lock().unwrap().push(line),
        Event::Notification { .. } => {}
    })
    .unwrap();
    Watched { supervisor, states, stderr }
}

fn wait_for(states: &mpsc::Receiver<HostState>, matches: impl Fn(&HostState) -> bool, within: Duration) -> HostState {
    let deadline = Instant::now() + within;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        match states.recv_timeout(left) {
            Ok(state) if matches(&state) => return state,
            Ok(_) => {}
            Err(_) => panic!("the state did not arrive in {within:?}"),
        }
    }
}

fn wait_until(within: Duration, ready: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + within;
    while !ready() {
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    true
}

fn ready_pid(state: &HostState) -> u32 {
    match state {
        HostState::Ready { pid, .. } => *pid,
        other => panic!("not ready: {other:?}"),
    }
}

fn pid_alive(pid: u32, supervisor: &Supervisor) -> bool {
    supervisor.call("who", Value::Null, Duration::from_secs(10)).ok().and_then(|value| value["pid"].as_u64()) == Some(u64::from(pid))
}

#[test]
fn the_host_becomes_ready_answers_calls_and_its_stderr_is_passed_on() {
    let watched = start("ok", fast());
    let pid = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    assert!(pid_alive(pid, &watched.supervisor));
    assert!(wait_until(Duration::from_secs(10), || watched.stderr.lock().unwrap().iter().any(|line| line == "fake host started")));
    watched.supervisor.stop();
    assert_eq!(watched.supervisor.state(), HostState::Stopped);
}

#[test]
fn a_host_that_dies_is_started_again_at_once() {
    let watched = start("ok", fast());
    let first = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    let killed = Instant::now();
    let _ = watched.supervisor.call("die", Value::Null, Duration::from_millis(500));
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
    assert!(matches!(&down, HostState::Down { reason, retry_in, .. } if reason.contains("exited") && retry_in.is_zero()), "{down:?}");
    let second = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    assert_ne!(first, second);
    assert!(killed.elapsed() < Duration::from_secs(30), "back after {:?}", killed.elapsed());
    watched.supervisor.stop();
}

#[test]
fn a_host_that_stops_answering_heartbeats_is_replaced() {
    let watched = start("ok", Timing { ping_timeout: Duration::from_millis(500), ..fast() });
    let first = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    let _ = watched.supervisor.call("hang", Value::Null, Duration::from_millis(500));
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
    assert!(matches!(&down, HostState::Down { reason, .. } if reason.contains("heartbeat")), "{down:?}");
    let second = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    assert_ne!(first, second);
    watched.supervisor.stop();
}

fn downs(states: &mpsc::Receiver<HostState>, within: Duration) -> Vec<String> {
    let deadline = Instant::now() + within;
    let mut reasons = Vec::new();
    while let Ok(state) = states.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
        if let HostState::Down { reason, .. } = state {
            reasons.push(reason);
        }
    }
    reasons
}

#[test]
fn a_host_that_answers_late_is_slow_not_stuck() {
    let watched = start("ok", Timing { ping_timeout: Duration::from_millis(200), ping_misses: 10, ..fast() });
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    watched.supervisor.call("answer-late", json!({ "ms": 450 }), Duration::from_secs(5)).unwrap();
    assert_eq!(downs(&watched.states, Duration::from_secs(5)), Vec::<String>::new());
    watched.supervisor.stop();
}

#[test]
fn a_silent_host_on_a_busy_machine_gets_more_time_and_the_reason_says_so() {
    let timing = Timing { ping_timeout: Duration::from_millis(200), busy_patience: Duration::from_secs(4), ..fast() };
    let watched = start_on(Machine::busy(0.01), spec("ok"), timing, None);
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    let silent = Instant::now();
    let _ = watched.supervisor.call("hang", Value::Null, Duration::from_millis(200));
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
    assert!(silent.elapsed() >= Duration::from_secs(3), "given up on after {:?}", silent.elapsed());
    assert!(matches!(&down, HostState::Down { reason, .. } if reason.contains("heartbeat") && overloaded(reason)), "{down:?}");
    watched.supervisor.stop();
}

#[test]
fn a_host_that_spins_on_a_busy_machine_is_caught_by_the_cpu_it_used() {
    let timing = Timing { ping_timeout: Duration::from_millis(200), ..fast() };
    let watched = start_on(Machine::busy(0.5), spec("ok"), timing, None);
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    let _ = watched.supervisor.call("hang", Value::Null, Duration::from_millis(200));
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(40));
    assert!(matches!(&down, HostState::Down { reason, .. } if reason.contains("heartbeat") && !overloaded(reason)), "{down:?}");
    watched.supervisor.stop();
}

#[test]
fn a_slow_start_that_keeps_using_cpu_is_waited_for() {
    let watched = start_on(Machine::busy(0.2), spec("late-ready"), Timing { ready_within: Duration::from_millis(500), ..fast() }, None);
    let first = wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. } | HostState::Down { .. }), Duration::from_secs(20));
    assert!(matches!(first, HostState::Ready { generation: 1, .. }), "{first:?}");
    watched.supervisor.stop();
}

#[test]
fn a_slow_start_that_reports_progress_is_waited_for_without_using_cpu() {
    let started = Instant::now();
    let watched = start("progress-ready", Timing { ready_within: Duration::from_secs(4), ..fast() });
    let first = wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. } | HostState::Down { .. }), Duration::from_secs(20));
    assert!(matches!(first, HostState::Ready { generation: 1, .. }), "{first:?}");
    assert!(started.elapsed() > Duration::from_secs(4), "ready came inside the quiet limit, so nothing was proven");
    watched.supervisor.stop();
}

fn overloaded_downs_at_the_same_step(reads_per_second: f64) -> Vec<bool> {
    let machine = Machine { slowdown: 1.0, cpu_per_second: Some(0.02), reads_per_second, since: Instant::now() };
    let timing = Timing { ready_within: Duration::from_secs(1), busy_patience: Duration::from_secs(6), ..fast() };
    let watched = start_on(machine, spec("same-step"), timing, None);
    let mut downs = Vec::new();
    while downs.len() < 3 {
        if let HostState::Down { reason, .. } = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(30)) {
            assert!(reason.contains("not ready in"), "{reason}");
            downs.push(overloaded(&reason));
        }
    }
    watched.supervisor.stop();
    downs
}

#[test]
fn a_host_that_hangs_at_the_same_step_again_and_again_is_stuck_even_if_something_in_it_keeps_ticking() {
    assert_eq!(overloaded_downs_at_the_same_step(0.0), [true, true, false]);
}

#[test]
fn hangs_are_counted_across_supervisors_that_share_a_history_until_a_start_succeeds() {
    let history = StartHistory::default();
    let down_with = |mode: &str| {
        let (send, states) = mpsc::channel();
        let send = Mutex::new(send);
        let machine = Machine { slowdown: 1.0, cpu_per_second: Some(0.02), reads_per_second: 0.0, since: Instant::now() };
        let timing = Timing { ready_within: Duration::from_secs(1), busy_patience: Duration::from_secs(6), ..fast() };
        let spec = spec(mode);
        let supervisor = Supervisor::start_with_history(move |_| spec.clone(), Arc::new(machine), timing, None, history.clone(), move |event| {
            if let Event::State(state) = event {
                let _ = send.lock().unwrap().send(state);
            }
        })
        .unwrap();
        let state = wait_for(&states, |state| matches!(state, HostState::Down { .. } | HostState::Ready { .. }), Duration::from_secs(30));
        supervisor.stop();
        match state {
            HostState::Down { reason, .. } => Some(overloaded(&reason)),
            _ => None,
        }
    };
    assert_eq!(["same-step", "same-step", "same-step", "ok", "same-step"].map(down_with), [Some(true), Some(true), Some(false), None, Some(true)]);
}

#[test]
fn a_host_still_reading_from_a_slow_disk_is_never_held_responsible_for_it() {
    assert_eq!(overloaded_downs_at_the_same_step(20.0), [true, true, true]);
}

#[test]
fn a_start_that_never_finishes_but_keeps_progressing_is_given_up_on_as_overloaded() {
    let started = Instant::now();
    let watched = start("progress-forever", Timing { ready_within: Duration::from_secs(4), busy_patience: Duration::from_secs(8), ..fast() });
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
    assert!(started.elapsed() >= Duration::from_secs(8), "given up on after {:?}", started.elapsed());
    assert!(matches!(&down, HostState::Down { reason, .. } if reason.contains("not ready") && overloaded(reason) && reason.contains("last step step-")), "{down:?}");
    watched.supervisor.stop();
}

#[test]
fn a_host_that_stalls_again_and_again_waits_longer_even_after_healthy_runs() {
    let timing = Timing { ping_timeout: Duration::from_millis(100), healthy_after: Duration::ZERO, ..fast() };
    let watched = start("ok", timing);
    let mut waits = Vec::new();
    for _ in 0..4 {
        wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
        let _ = watched.supervisor.call("hang", Value::Null, Duration::from_millis(100));
        if let HostState::Down { retry_in, .. } = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20)) {
            waits.push(retry_in.as_millis());
        }
    }
    assert_eq!(waits, [0, 100, 200, 400]);
    watched.supervisor.stop();
}

#[test]
fn a_host_that_recovers_after_brief_heartbeat_misses_is_not_replaced() {
    let watched = start("ok", Timing { ping_every: Duration::from_millis(50), ping_timeout: Duration::from_millis(250), ..fast() });
    let first = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    for expected in [2u64, 4u64] {
        watched.supervisor.call("drop-pings", json!({ "count": 2 }), Duration::from_secs(5)).unwrap();
        let mut answered_at_drop = None;
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            while let Ok(state) = watched.states.try_recv() {
                assert!(!matches!(state, HostState::Down { .. }), "host restarted on transient miss: {state:?}");
            }
            let info = watched.supervisor.call("who", Value::Null, Duration::from_secs(5)).unwrap();
            assert_eq!(info["pid"].as_u64(), Some(u64::from(first)));
            let answered = info["answeredPings"].as_u64().unwrap_or(0);
            if info["droppedPings"].as_u64().unwrap_or(0) >= expected && answered > *answered_at_drop.get_or_insert(answered) {
                break;
            }
            assert!(Instant::now() < deadline, "no heartbeat answered after {expected} dropped pings");
            std::thread::sleep(Duration::from_millis(30));
        }
    }
    while let Ok(state) = watched.states.try_recv() {
        assert!(!matches!(state, HostState::Down { .. }), "host restarted on transient miss: {state:?}");
    }
    watched.supervisor.stop();
}

#[test]
fn a_host_that_keeps_failing_waits_longer_each_time() {
    let watched = start("exit-at-once", fast());
    let mut waits = Vec::new();
    let mut downs = Vec::new();
    while waits.len() < 4 {
        if let HostState::Down { retry_in, reason, .. } = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20)) {
            assert!(reason.contains("before it was ready"), "{reason}");
            waits.push(retry_in.as_millis());
            downs.push(Instant::now());
        }
    }
    assert_eq!(waits, [0, 100, 200, 400]);
    for (index, pair) in downs.windows(2).enumerate() {
        let waited = pair[1].duration_since(pair[0]).as_millis();
        assert!(waited >= waits[index], "down #{} came {waited} ms after the previous one, which announced {} ms", index + 2, waits[index]);
    }
    watched.supervisor.stop();
}

#[test]
fn a_host_that_gets_nowhere_before_loading_plugins_is_given_the_full_wait_and_not_blamed() {
    let watched = start("slow-ready", Timing { ready_within: Duration::from_millis(500), busy_patience: Duration::from_secs(3), ..fast() });
    let started = Instant::now();
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
    assert!(started.elapsed() >= Duration::from_millis(2500), "given up on after {:?}", started.elapsed());
    assert!(matches!(&down, HostState::Down { reason, .. } if overloaded(reason) && reason.contains("last step none")), "{down:?}");
    watched.supervisor.stop();
}

#[test]
fn a_host_that_is_never_ready_is_given_up_on_after_the_deadline() {
    let watched = start("same-step", Timing { ready_within: Duration::from_millis(500), ..fast() });
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(10));
    assert!(matches!(&down, HostState::Down { reason, .. } if reason.contains("not ready") && !overloaded(reason)), "{down:?}");
    watched.supervisor.stop();
}

#[test]
fn stopping_asks_the_host_to_stop_and_calls_fail_afterwards() {
    let watched = start("ok", fast());
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    let started = Instant::now();
    watched.supervisor.stop();
    assert!(started.elapsed() < Duration::from_secs(15), "stopped after {:?}", started.elapsed());
    assert!(watched.supervisor.call("who", Value::Null, Duration::from_millis(200)).is_err());
}

#[test]
fn a_host_that_dies_is_noticed_without_waiting_for_the_next_heartbeat() {
    let watched = start("ok", Timing { ping_every: Duration::from_secs(120), ..fast() });
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    let killed = Instant::now();
    let _ = watched.supervisor.call("die", Value::Null, Duration::from_millis(500));
    wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(60));
    assert!(killed.elapsed() < Duration::from_secs(60), "noticed after {:?}, the heartbeat is every 120 s", killed.elapsed());
    watched.supervisor.stop();
}

#[test]
fn each_start_asks_for_its_own_spec_so_a_failing_host_can_come_back_differently() {
    let (tx, states) = mpsc::channel();
    let tx = Mutex::new(tx);
    let asked = Arc::new(Mutex::new(Vec::new()));
    let seen = asked.clone();
    let supervisor = Supervisor::start_with(
        move |generation| {
            seen.lock().unwrap().push(generation);
            spec(if generation < 3 { "exit-at-once" } else { "ok" })
        },
        Arc::new(Machine::calm()),
        fast(),
        move |event| {
            if let Event::State(state) = event {
                let _ = tx.lock().unwrap().send(state);
            }
        },
    )
    .unwrap();
    let ready = wait_for(&states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    assert!(matches!(ready, HostState::Ready { generation: 3, .. }), "{ready:?}");
    assert_eq!(*asked.lock().unwrap(), [1, 2, 3]);
    supervisor.stop();
}

fn slow_table(finished: Arc<Mutex<Vec<&'static str>>>) -> Serve {
    let mut serve = Serve::new();
    serve.add("app.echo", Duration::from_secs(30), |params, _| Ok(json!({ "echo": params }))).unwrap();
    serve
        .add("test.until-cancelled", Duration::from_secs(30), move |_, call| {
            call.progress(json!("started"));
            let since = Instant::now();
            while !call.cancelled() && since.elapsed() < Duration::from_secs(20) {
                std::thread::sleep(Duration::from_millis(5));
            }
            finished.lock().unwrap().push(if call.cancelled() { "cancelled" } else { "answered" });
            Ok(json!("late"))
        })
        .unwrap();
    serve
}

#[test]
fn the_host_calls_rust_through_the_supervisor() {
    let watched = start_serving(spec("ok"), fast(), Some(slow_table(Arc::default())));
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    let answer = watched.supervisor.call("ask", json!({ "method": "app.echo", "params": [1, 2] }), Duration::from_secs(30)).unwrap();
    assert_eq!(answer, json!({ "result": { "echo": [1, 2] } }));
    let answer = watched.supervisor.call("ask", json!({ "method": "nope" }), Duration::from_secs(30)).unwrap();
    assert_eq!(answer["error"]["code"], "no-method");
    watched.supervisor.stop();
}

#[test]
fn a_host_killed_while_rust_works_for_it_comes_back_and_the_late_result_is_dropped() {
    let finished = Arc::new(Mutex::new(Vec::new()));
    let watched = start_serving(spec("ok"), fast(), Some(slow_table(finished.clone())));
    let first = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    let _ = watched.supervisor.call("ask-then-die", json!({ "method": "test.until-cancelled" }), Duration::from_millis(500));
    wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(30));
    let second = ready_pid(&wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20)));
    assert_ne!(first, second);
    let answer = watched.supervisor.call("ask", json!({ "method": "app.echo", "params": "again" }), Duration::from_secs(30)).unwrap();
    assert_eq!(answer, json!({ "result": { "echo": "again" } }));
    let deadline = Instant::now() + Duration::from_secs(30);
    while finished.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(*finished.lock().unwrap(), ["cancelled"]);
    watched.supervisor.stop();
}

#[test]
fn a_host_speaking_another_protocol_is_refused_with_both_versions() {
    let watched = start_serving(spec_speaking("ok", 1), fast(), None);
    let down = wait_for(&watched.states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
    assert!(matches!(&down, HostState::Down { reason, .. } if reason.contains("protocol 1") && reason.contains("protocol 2")), "{down:?}");
    watched.supervisor.stop();
}

#[test]
fn rust_events_reach_the_host_only_while_it_runs() {
    let watched = start("ok", fast());
    wait_for(&watched.states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
    assert!(watched.supervisor.emit("changed", json!({ "n": 1 })).is_ok());
    watched.supervisor.stop();
    assert!(watched.supervisor.emit("changed", json!({ "n": 2 })).is_err());
}

#[test]
fn stderr_written_right_before_exit_is_delivered_before_down_state() {
    let seen_on_down = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let captured = seen_on_down.clone();
    let stderr_buf = Arc::new(Mutex::new(Vec::<String>::new()));
    let (tx, states) = mpsc::channel();
    let tx = Mutex::new(tx);
    let spec = spec("ok");
    let supervisor = Supervisor::start_serving(
        move |_| spec.clone(),
        Arc::new(Machine::calm()),
        fast(),
        None,
        move |event| match event {
            Event::Stderr(line) => {
                if line == "crash-padding-0" {
                    std::thread::sleep(Duration::from_millis(80));
                }
                stderr_buf.lock().unwrap().push(line);
            }
            Event::State(HostState::Starting { .. }) => stderr_buf.lock().unwrap().clear(),
            Event::State(state @ HostState::Down { .. }) => {
                captured.lock().unwrap().push(std::mem::take(&mut *stderr_buf.lock().unwrap()));
                let _ = tx.lock().unwrap().send(state);
            }
            Event::State(state) => {
                let _ = tx.lock().unwrap().send(state);
            }
            Event::Notification { .. } => {}
        },
    )
    .unwrap();

    for round in 0..3 {
        wait_for(&states, |state| matches!(state, HostState::Ready { .. }), Duration::from_secs(20));
        let marker = format!("fatal: last-line-before-exit-{round}");
        let _ = supervisor.call("die-with-stderr", json!({ "marker": marker }), Duration::from_millis(500));
        wait_for(&states, |state| matches!(state, HostState::Down { .. }), Duration::from_secs(20));
        let recorded = seen_on_down.lock().unwrap();
        let last_lines = recorded.last().expect("down event recorded stderr");
        assert!(
            last_lines.iter().any(|line| line == &marker),
            "round {round} missed final stderr before HostState::Down; got {last_lines:?}"
        );
    }
    supervisor.stop();
}
