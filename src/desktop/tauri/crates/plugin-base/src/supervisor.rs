use std::{
    ffi::OsString,
    io::{BufRead, BufReader},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{mpsc, Arc, Condvar, Mutex, MutexGuard},
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime},
};

use serde_json::{json, Value};

use crate::{
    patience::{slowdown, Patience, StartHistory, Startup, Verdict, OVERLOADED},
    rpc::{Rpc, RpcError, PROTOCOL},
    serve::Serve,
};

#[derive(Debug, Clone, Default)]
pub struct HostSpec {
    pub program: PathBuf,
    pub args: Vec<OsString>,
    pub env: Vec<(OsString, OsString)>,
    pub current_dir: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    pub ready_within: Duration,
    pub ping_every: Duration,
    pub ping_timeout: Duration,
    pub ping_misses: u32,
    pub first_backoff: Duration,
    pub max_backoff: Duration,
    pub healthy_after: Duration,
    pub busy_patience: Duration,
    pub stall_backoff: Duration,
    pub max_stall_backoff: Duration,
    pub stalls_forgotten_after: Duration,
    pub stop_grace: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ready_within: Duration::from_secs(60),
            ping_every: Duration::from_secs(5),
            ping_timeout: Duration::from_secs(3),
            ping_misses: 3,
            first_backoff: Duration::from_millis(250),
            max_backoff: Duration::from_secs(30),
            healthy_after: Duration::from_secs(60),
            busy_patience: Duration::from_secs(300),
            stall_backoff: Duration::from_secs(5),
            max_stall_backoff: Duration::from_secs(300),
            stalls_forgotten_after: Duration::from_secs(600),
            stop_grace: Duration::from_secs(2),
        }
    }
}

fn doubled(first: Duration, times: u32, most: Duration) -> Duration {
    if times == 0 {
        return Duration::ZERO;
    }
    first.saturating_mul(1u32.checked_shl(times - 1).unwrap_or(u32::MAX)).min(most)
}

impl Timing {
    pub fn backoff(&self, failures: u32) -> Duration {
        doubled(self.first_backoff, failures, self.max_backoff)
    }

    pub fn stall_backoff(&self, stalls: u32) -> Duration {
        doubled(self.stall_backoff, stalls, self.max_stall_backoff)
    }

    pub fn longest_outage(&self) -> Duration {
        let start = self.busy_patience.max(self.ready_within) + self.ready_within / READY_CHECKS * 2;
        self.max_stall_backoff.max(self.max_backoff) + start + self.stop_grace
    }
}

pub trait Containment: Send + Sync {
    fn prepare(&self, command: &mut Command);
    fn adopt(&self, child: &Child) -> Result<Box<dyn Send>, String>;
    fn cpu_time(&self, _process_id: u32) -> Option<Duration> {
        None
    }
    fn read_operations(&self, _process_id: u32) -> Option<u64> {
        None
    }
    fn slowdown(&self) -> f64 {
        slowdown()
    }
}

pub struct NoContainment;

impl Containment for NoContainment {
    fn prepare(&self, _command: &mut Command) {}
    fn adopt(&self, _child: &Child) -> Result<Box<dyn Send>, String> {
        Ok(Box::new(()))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum HostState {
    Starting { generation: u32 },
    Ready { generation: u32, pid: u32, ready: Value },
    Down { generation: u32, reason: String, retry_in: Duration },
    Stopped,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(HostState),
    Notification { method: String, params: Value },
    Stderr(String),
}

type OnEvent = Arc<dyn Fn(Event) + Send + Sync>;

struct Control {
    stop: bool,
    restart: bool,
    poke: bool,
}

struct Inner {
    state: Mutex<HostState>,
    rpc: Mutex<Option<Rpc>>,
    control: Mutex<Control>,
    wake: Condvar,
    on_event: OnEvent,
    serve: Option<Arc<Serve>>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Inner {
    fn set(&self, state: HostState) {
        *lock(&self.state) = state.clone();
        (self.on_event)(Event::State(state));
    }

    fn pause(&self, duration: Duration, poke_wakes: bool) -> bool {
        let deadline = Instant::now() + duration;
        let mut control = lock(&self.control);
        loop {
            if control.stop || control.restart {
                return control.stop;
            }
            if std::mem::take(&mut control.poke) && poke_wakes {
                return false;
            }
            let left = deadline.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return false;
            }
            control = self.wake.wait_timeout(control, left).map(|(guard, _)| guard).unwrap_or_else(|poisoned| poisoned.into_inner().0);
        }
    }

    fn poke(&self) {
        lock(&self.control).poke = true;
        self.wake.notify_all();
    }

    fn stopping(&self) -> bool {
        lock(&self.control).stop
    }

    fn take_restart(&self) -> bool {
        std::mem::take(&mut lock(&self.control).restart)
    }
}

pub struct Supervisor {
    inner: Arc<Inner>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Supervisor {
    pub fn start(spec: HostSpec, containment: Arc<dyn Containment>, timing: Timing, on_event: impl Fn(Event) + Send + Sync + 'static) -> Result<Self, String> {
        Self::start_with(move |_| spec.clone(), containment, timing, on_event)
    }

    pub fn start_with(
        spec_for: impl FnMut(u32) -> HostSpec + Send + 'static,
        containment: Arc<dyn Containment>,
        timing: Timing,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::start_serving(spec_for, containment, timing, None, on_event)
    }

    pub fn start_serving(
        spec_for: impl FnMut(u32) -> HostSpec + Send + 'static,
        containment: Arc<dyn Containment>,
        timing: Timing,
        serve: Option<Arc<Serve>>,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        Self::start_with_history(spec_for, containment, timing, serve, StartHistory::default(), on_event)
    }

    pub fn start_with_history(
        spec_for: impl FnMut(u32) -> HostSpec + Send + 'static,
        containment: Arc<dyn Containment>,
        timing: Timing,
        serve: Option<Arc<Serve>>,
        history: StartHistory,
        on_event: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let inner = Arc::new(Inner {
            state: Mutex::new(HostState::Starting { generation: 1 }),
            rpc: Mutex::new(None),
            control: Mutex::new(Control { stop: false, restart: false, poke: false }),
            wake: Condvar::new(),
            on_event: Arc::new(on_event),
            serve,
        });
        let running = inner.clone();
        let worker = thread::Builder::new()
            .name("plugin-host-supervisor".into())
            .spawn(move || supervise(&running, spec_for, containment.as_ref(), timing, &history))
            .map_err(|error| format!("could not start the plugin host supervisor: {error}"))?;
        Ok(Self { inner, worker: Mutex::new(Some(worker)) })
    }

    pub fn state(&self) -> HostState {
        lock(&self.inner.state).clone()
    }

    pub fn call(&self, method: &str, params: Value, timeout: Duration) -> Result<Value, RpcError> {
        let rpc = lock(&self.inner.rpc).clone();
        match rpc {
            Some(rpc) => rpc.call(method, params, timeout),
            None => Err(RpcError::PeerGone("the plugin host is not running".into())),
        }
    }

    pub fn emit(&self, name: &str, data: Value) -> Result<(), RpcError> {
        let rpc = lock(&self.inner.rpc).clone();
        match rpc {
            Some(rpc) => rpc.emit(name, data),
            None => Err(RpcError::PeerGone("the plugin host is not running".into())),
        }
    }

    pub fn restart(&self) {
        lock(&self.inner.control).restart = true;
        self.inner.wake.notify_all();
    }

    pub fn stop(&self) {
        lock(&self.inner.control).stop = true;
        self.inner.wake.notify_all();
        if let Some(worker) = lock(&self.worker).take() {
            let _ = worker.join();
        }
    }
}

impl Drop for Supervisor {
    fn drop(&mut self) {
        self.stop();
    }
}

struct Running {
    child: Child,
    rpc: Rpc,
    ready: mpsc::Receiver<Value>,
    progress: Option<mpsc::Receiver<String>>,
    stderr_done: Option<mpsc::Receiver<()>>,
    rpc_done: mpsc::Receiver<()>,
    _guard: Box<dyn Send>,
}

fn host_command(spec: &HostSpec) -> Command {
    let mut command = crate::node::node_command(&spec.program);
    command.args(&spec.args).envs(spec.env.iter().map(|(key, value)| (key, value))).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = &spec.current_dir {
        command.current_dir(dir);
    }
    command
}

fn launch(inner: &Arc<Inner>, spec: &HostSpec, containment: &dyn Containment) -> Result<Running, String> {
    let mut command = host_command(spec);
    containment.prepare(&mut command);
    let mut child = command.spawn().map_err(|error| format!("could not start {}: {error}", spec.program.display()))?;
    let guard = match containment.adopt(&child) {
        Ok(guard) => guard,
        Err(error) => {
            let _ = child.kill();
            let _ = child.wait();
            return Err(error);
        }
    };
    let (Some(stdin), Some(stdout), Some(stderr)) = (child.stdin.take(), child.stdout.take(), child.stderr.take()) else {
        let _ = child.kill();
        let _ = child.wait();
        return Err("the plugin host's pipes were not set up".into());
    };
    let (ready_tx, ready) = mpsc::channel();
    let (progress_tx, progress) = mpsc::channel();
    let (rpc_done_tx, rpc_done) = mpsc::channel();
    let events = inner.on_event.clone();
    let watcher = Arc::downgrade(inner);
    let rpc = Rpc::start_serving(
        stdout,
        stdin,
        inner.serve.clone(),
        move |method, params| {
            if method == "ready" {
                let _ = ready_tx.send(params);
            } else if method == STARTING {
                let _ = progress_tx.send(params.get("step").and_then(Value::as_str).unwrap_or("unnamed").to_owned());
            } else {
                events(Event::Notification { method: method.to_owned(), params });
            }
        },
        move |_| {
            let _ = rpc_done_tx.send(());
            if let Some(inner) = watcher.upgrade() {
                inner.poke();
            }
        },
    );
    let (stderr_done_tx, stderr_done) = mpsc::channel();
    let events = inner.on_event.clone();
    let stderr_done = thread::Builder::new()
        .name("plugin-host-stderr".into())
        .spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                events(Event::Stderr(line));
            }
            let _ = stderr_done_tx.send(());
        })
        .ok()
        .map(|_| stderr_done);
    Ok(Running { child, rpc, ready, progress: Some(progress), stderr_done, rpc_done, _guard: guard })
}

fn exited(child: &mut Child) -> Option<String> {
    match child.try_wait() {
        Ok(Some(status)) => Some(format!("the plugin host exited ({status})")),
        Ok(None) => None,
        Err(error) => Some(format!("could not check the plugin host: {error}")),
    }
}

const EXIT_GRACE: Duration = Duration::from_millis(500);

fn exit_reason(child: &mut Child, within: Duration) -> Option<String> {
    let deadline = Instant::now() + within;
    loop {
        if let Some(reason) = exited(child) {
            return Some(reason);
        }
        if Instant::now() >= deadline {
            return None;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

fn check_protocol(ready: Value) -> Result<Value, String> {
    match ready.get("protocol").and_then(Value::as_u64) {
        Some(PROTOCOL) => Ok(ready),
        Some(other) => Err(format!("the plugin host speaks protocol {other}, but this app only speaks protocol {PROTOCOL}; the host and the app do not match")),
        None => Err(format!("the plugin host did not say which protocol it speaks; this app only speaks protocol {PROTOCOL}")),
    }
}

struct Down {
    reason: String,
    stalled: bool,
}

impl From<String> for Down {
    fn from(reason: String) -> Self {
        Self { reason, stalled: false }
    }
}

impl From<&str> for Down {
    fn from(reason: &str) -> Self {
        reason.to_owned().into()
    }
}

fn stalled(what: String, verdict: Verdict, evidence: String) -> Down {
    let why = if verdict == Verdict::Overloaded { format!("; {OVERLOADED}") } else { String::new() };
    Down { reason: format!("{what}{why} [{evidence}]"), stalled: true }
}

const READY_CHECKS: u32 = 10;
const STARTING: &str = "starting";

fn wait_ready(inner: &Inner, running: &mut Running, containment: &dyn Containment, timing: &Timing, history: &StartHistory) -> Result<Value, Down> {
    let pid = running.child.id();
    let mut startup = Startup::new(timing.ready_within, timing.busy_patience.max(timing.ready_within), containment.cpu_time(pid), containment.read_operations(pid));
    let tick = timing.ready_within / READY_CHECKS;
    let mut checked = Instant::now();
    loop {
        match running.ready.recv_timeout(Duration::from_millis(50)) {
            Ok(ready) => {
                running.progress = None;
                history.ready();
                return check_protocol(ready).map_err(Down::from);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => return Err("the plugin host closed its output before it was ready".into()),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if let Some(reason) = exited(&mut running.child) {
            return Err(format!("{reason} before it was ready").into());
        }
        if inner.stopping() {
            return Err("stopping".into());
        }
        if checked.elapsed() < tick {
            continue;
        }
        let elapsed = checked.elapsed().min(tick * 2);
        checked = Instant::now();
        let step = running.progress.as_ref().and_then(|progress| progress.try_iter().last());
        let mut verdict = startup.note(elapsed, containment.cpu_time(pid), containment.read_operations(pid), step);
        if verdict != Verdict::Wait {
            if history.hung_again(startup.hung_at()) {
                verdict = Verdict::Stuck;
            }
            return Err(stalled(format!("the plugin host was not ready in {} s", startup.wall().as_secs()), verdict, startup.evidence()));
        }
    }
}

const SLEEP_GAP: Duration = Duration::from_secs(5);

fn crossed_sleep(expected: Duration, mono_elapsed: Duration, wall_elapsed: Duration) -> bool {
    let limit = expected.saturating_add(SLEEP_GAP);
    mono_elapsed > limit || wall_elapsed > limit
}

fn heartbeat_timeout_reason(misses: u32, timeout: Duration) -> String {
    if misses <= 1 {
        format!("the plugin host did not answer a heartbeat in {} ms", timeout.as_millis())
    } else {
        format!("the plugin host did not answer {misses} heartbeats in a row ({} ms each)", timeout.as_millis())
    }
}

fn watch(inner: &Inner, running: &mut Running, containment: &dyn Containment, timing: &Timing) -> Option<Down> {
    let pid = running.child.id();
    let allowance = timing.ping_timeout * timing.ping_misses.max(1);
    let mut missed = 0u32;
    let mut silence: Option<Patience> = None;
    let mut quiet_since = Instant::now();
    let mut heard = running.rpc.heard();
    let mut wake_grace = false;
    loop {
        let pause_mono = Instant::now();
        let pause_wall = SystemTime::now();
        if inner.pause(timing.ping_every, true) {
            return None;
        }
        if inner.take_restart() {
            return Some("asked to restart".into());
        }
        if let Some(reason) = exited(&mut running.child) {
            return Some(reason.into());
        }
        let pause_wall_elapsed = pause_wall.elapsed().unwrap_or_default();
        if crossed_sleep(timing.ping_every, pause_mono.elapsed(), pause_wall_elapsed) {
            missed = 0;
            silence = None;
            quiet_since = Instant::now();
            wake_grace = true;
        }
        let ping_mono = Instant::now();
        let ping_wall = SystemTime::now();
        match running.rpc.call("ping", Value::Null, timing.ping_timeout) {
            Ok(_) => {
                missed = 0;
                silence = None;
                wake_grace = false;
                heard = running.rpc.heard();
                quiet_since = Instant::now();
            }
            Err(RpcError::Timeout { .. }) => {
                if inner.stopping() {
                    return None;
                }
                if inner.take_restart() {
                    return Some("asked to restart".into());
                }
                if let Some(reason) = exited(&mut running.child) {
                    return Some(reason.into());
                }
                let ping_wall_elapsed = ping_wall.elapsed().unwrap_or_default();
                if crossed_sleep(timing.ping_timeout, ping_mono.elapsed(), ping_wall_elapsed) {
                    missed = 0;
                    silence = None;
                    quiet_since = Instant::now();
                    wake_grace = true;
                    continue;
                }
                if std::mem::take(&mut wake_grace) {
                    continue;
                }
                let heard_now = running.rpc.heard();
                if std::mem::replace(&mut heard, heard_now) != heard_now {
                    missed = 0;
                    silence = None;
                    quiet_since = Instant::now();
                    continue;
                }
                missed += 1;
                let patience = silence.get_or_insert_with(|| Patience::new(allowance, timing.busy_patience.max(allowance), containment.cpu_time(pid)));
                let slowdown = containment.slowdown();
                let elapsed = quiet_since.elapsed();
                quiet_since = Instant::now();
                let verdict = patience.note(timing.ping_timeout, elapsed, slowdown, containment.cpu_time(pid));
                if verdict != Verdict::Wait {
                    return Some(stalled(heartbeat_timeout_reason(missed, timing.ping_timeout), verdict, patience.evidence()));
                }
            }
            Err(error) => return Some(exit_reason(&mut running.child, EXIT_GRACE).unwrap_or_else(|| error.to_string()).into()),
        }
    }
}

fn shut(running: &mut Running, grace: Duration, polite: bool) {
    if polite {
        let _ = running.rpc.call("stop", json!(null), grace);
    }
    running.rpc.close_input();
    let deadline = Instant::now() + grace;
    while Instant::now() < deadline {
        if exited(&mut running.child).is_some() {
            return;
        }
        thread::sleep(Duration::from_millis(20));
    }
    let _ = running.child.kill();
    let _ = running.child.wait();
}

const PIPE_DRAIN_WAIT: Duration = Duration::from_millis(500);

fn finish(mut running: Running, grace: Duration, polite: bool) {
    shut(&mut running, grace, polite);
    let stderr_done = running.stderr_done.take();
    let rpc_done = running.rpc_done;
    drop(running._guard);
    let deadline = Instant::now() + PIPE_DRAIN_WAIT;
    let _ = rpc_done.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    if let Some(stderr_done) = stderr_done {
        let _ = stderr_done.recv_timeout(deadline.saturating_duration_since(Instant::now()));
    }
}

fn supervise(inner: &Arc<Inner>, mut spec_for: impl FnMut(u32) -> HostSpec, containment: &dyn Containment, timing: Timing, history: &StartHistory) {
    let mut failures = 0u32;
    let mut stalls = 0u32;
    let mut generation = 0u32;
    while !inner.stopping() {
        generation += 1;
        inner.take_restart();
        let spec = spec_for(generation);
        inner.set(HostState::Starting { generation });
        let outcome = launch(inner, &spec, containment).map_err(Down::from).and_then(|mut running| match wait_ready(inner, &mut running, containment, &timing, history) {
            Ok(ready) => Ok((running, ready)),
            Err(reason) => {
                finish(running, Duration::from_millis(200), false);
                Err(reason)
            }
        });
        let down = match outcome {
            Ok((mut running, ready)) => {
                *lock(&inner.rpc) = Some(running.rpc.clone());
                inner.set(HostState::Ready { generation, pid: running.child.id(), ready });
                let started = Instant::now();
                let down = watch(inner, &mut running, containment, &timing);
                lock(&inner.rpc).take();
                if started.elapsed() >= timing.healthy_after {
                    failures = 0;
                }
                if started.elapsed() >= timing.stalls_forgotten_after {
                    stalls = 0;
                }
                match down {
                    None => {
                        finish(running, timing.stop_grace, true);
                        break;
                    }
                    Some(down) => {
                        finish(running, Duration::from_millis(200), false);
                        down
                    }
                }
            }
            Err(down) => down,
        };
        if inner.stopping() {
            break;
        }
        failures += 1;
        let mut retry_in = timing.backoff(failures - 1);
        if down.stalled {
            retry_in = retry_in.max(timing.stall_backoff(stalls));
            stalls = stalls.saturating_add(1);
        }
        inner.set(HostState::Down { generation, reason: down.reason, retry_in });
        if inner.pause(retry_in, false) {
            break;
        }
    }
    lock(&inner.rpc).take();
    inner.set(HostState::Stopped);
}

#[cfg(test)]
mod tests {
    use std::{
        collections::BTreeMap,
        ffi::{OsStr, OsString},
        time::Duration,
    };

    use super::{crossed_sleep, heartbeat_timeout_reason, host_command, HostSpec, Timing};
    use crate::node::NODE_ENV_NOT_INHERITED;

    #[test]
    fn default_heartbeat_requires_consecutive_misses_and_allows_brief_stalls() {
        let timing = Timing::default();
        assert_eq!(timing.ping_every, Duration::from_secs(5));
        assert_eq!(timing.ping_timeout, Duration::from_secs(3));
        assert_eq!(timing.ping_misses, 3);
    }

    #[test]
    fn sleep_detection_catches_wall_and_monotonic_jumps_without_flagging_normal_timeouts() {
        let timeout = Duration::from_secs(3);
        assert!(!crossed_sleep(timeout, Duration::from_millis(3100), Duration::from_millis(3100)));
        assert!(!crossed_sleep(timeout, Duration::from_secs(3), Duration::ZERO));
        assert!(crossed_sleep(timeout, Duration::from_secs(3), Duration::from_secs(20)));
        assert!(crossed_sleep(timeout, Duration::from_secs(20), Duration::from_secs(20)));
    }

    #[test]
    fn heartbeat_timeout_reason_keeps_the_heartbeat_keyword_for_single_and_consecutive_misses() {
        assert_eq!(heartbeat_timeout_reason(1, Duration::from_secs(2)), "the plugin host did not answer a heartbeat in 2000 ms");
        let consecutive = heartbeat_timeout_reason(3, Duration::from_secs(3));
        assert_eq!(consecutive, "the plugin host did not answer 3 heartbeats in a row (3000 ms each)");
        assert!(consecutive.contains("heartbeat"));
    }

    #[test]
    fn the_first_restart_is_immediate_then_the_wait_doubles_up_to_the_cap() {
        let timing = Timing::default();
        let waits: Vec<u128> = (0..10).map(|failures| timing.backoff(failures).as_millis()).collect();
        assert_eq!(waits, [0, 250, 500, 1000, 2000, 4000, 8000, 16000, 30000, 30000]);
        assert_eq!(timing.backoff(u32::MAX), Duration::from_secs(30));
    }

    #[test]
    fn the_host_does_not_inherit_variables_that_change_how_node_runs_but_keeps_its_own() {
        let spec = HostSpec {
            program: "node".into(),
            args: vec!["host.mjs".into()],
            env: vec![("FUYU_PLUGIN_HOST".into(), "1".into()), ("NODE_PATH".into(), "/set/by/fuyu".into())],
            current_dir: None,
        };
        let command = host_command(&spec);
        let envs: BTreeMap<OsString, Option<OsString>> = command.get_envs().map(|(key, value)| (key.to_os_string(), value.map(OsStr::to_os_string))).collect();
        for name in NODE_ENV_NOT_INHERITED.iter().filter(|name| **name != "NODE_PATH") {
            assert_eq!(envs.get(OsStr::new(name)), Some(&None), "{name} should be removed");
        }
        assert_eq!(envs.get(OsStr::new("NODE_PATH")), Some(&Some("/set/by/fuyu".into())));
        assert_eq!(envs.get(OsStr::new("FUYU_PLUGIN_HOST")), Some(&Some("1".into())));
        assert!(!envs.contains_key(OsStr::new("NODE_EXTRA_CA_CERTS")));
    }
}
