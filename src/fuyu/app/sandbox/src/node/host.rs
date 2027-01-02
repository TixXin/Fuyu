use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{Arc, atomic::Ordering, mpsc},
    time::{Duration, Instant},
};

use app_kernel::{Ending, Fault, Hears, Refusal};
use serde::Deserialize;
use tokio::sync::oneshot;

use super::{Alive, Event, Group, Host, Manager, NodeUsage, Request, process::Process};
use crate::{
    frame::{ANSWER, ENDED, Frame, GONE, HELLO, LIMIT, LOAD, LOG, OVERSIZE, PIECE, STOP},
    lane::fault,
    lock,
    serve::Gone,
};

const PING: u8 = 5;
const CREDIT: u8 = 6;
const READY: u8 = 16;
const PONG: u8 = 17;
const PUSH: u8 = 18;
const STOPPING: u8 = 19;
const VERSION: u8 = 1;
const START: Duration = Duration::from_secs(60);
const BEAT: Duration = Duration::from_secs(1);
const CHECK: Duration = Duration::from_millis(100);
const SILENT: Duration = Duration::from_secs(10);
const UNANSWERED: Duration = Duration::from_secs(21);
const TERMINATE: Duration = Duration::from_secs(2);
const WARNING: u64 = 512 << 20;
const CRITICAL: u64 = 768 << 20;
const SUSPECT_HEAP: u64 = 64 << 20;
const SLEEP_JUMP: Duration = Duration::from_secs(5);

fn progress(gap: Duration) -> Duration {
    if gap > SLEEP_JUMP {
        Duration::ZERO
    } else {
        gap.min(CHECK * 2)
    }
}

#[derive(Deserialize)]
struct Hello {
    version: u8,
    node: String,
    features: Vec<String>,
}

#[derive(Deserialize)]
struct Memory {
    rss: u64,
    heaps: HashMap<u32, u64>,
}

type PendingLoad = (oneshot::Sender<Result<(), Refusal>>, Vec<u8>);

struct Seat {
    plugin: Arc<str>,
    memory_mb: u32,
    hears: Arc<dyn Hears>,
    stopped: Arc<std::sync::atomic::AtomicBool>,
    waiting: Option<PendingLoad>,
    turn: Option<Duration>,
    stopping: Option<Duration>,
    fault: Option<Ending>,
    alive: Alive,
}

impl Seat {
    fn new(request: Request) -> Self {
        Self {
            plugin: request.plugin,
            memory_mb: request.memory_mb,
            hears: request.hears,
            stopped: request.stopped,
            waiting: Some((request.ready, request.load)),
            turn: None,
            stopping: None,
            fault: None,
            alive: request.alive,
        }
    }

    fn load(&mut self, copy: u32, process: &Process) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        if let Some((ready, load)) = self.waiting.take() {
            process.send(Frame::new(LOAD, copy, load));
            drop(ready.send(Ok(())));
        }
    }

    fn stop(&mut self, copy: u32, process: &Process) {
        if self.stopping.is_none() {
            self.stopping = Some(Duration::ZERO);
            process.send(Frame::new(STOP, copy, Vec::new()));
        }
    }

    fn fail(&mut self, copy: u32, process: &Process, fault: Fault, detail: &str) {
        self.fault = Some(Ending::Fault { fault, detail: detail.into() });
        self.stop(copy, process);
    }

    fn is_suspect(&self) -> bool {
        is_suspect(
            self.stopped.load(Ordering::Acquire),
            self.turn.is_some(),
            self.fault.is_some(),
            self.stopping,
        )
    }

    fn tell(self, lost: bool, alone: bool, detail: &str) {
        if self.stopped.load(Ordering::Acquire) {
            return;
        }
        drop(self.alive);
        if let Some((ready, _)) = self.waiting {
            drop(ready.send(Err(Refusal::Failed(detail.to_owned()))));
        } else if lost {
            self.hears.ended(Ending::ProcessLost { running: self.turn.is_some(), alone });
        } else if let Some(ending) = self.fault {
            self.hears.ended(ending);
        } else {
            self.hears.ended(Ending::Fault {
                fault: Fault::Code,
                detail: "Node Worker exited".into(),
            });
        }
    }
}

struct Session {
    manager: Arc<Manager>,
    expected: Option<(String, u32)>,
    host: Arc<Host>,
    group: Group,
    seats: HashMap<u32, Seat>,
    ready: bool,
    silent: Duration,
    ping: Duration,
    high: Duration,
    warned: bool,
}

enum Exit {
    Empty(Seat),
    Lost(&'static str),
    Close,
}

struct MarkDone(Arc<Host>);

impl Drop for MarkDone {
    fn drop(&mut self) {
        self.0.mark_done();
    }
}

pub(super) fn run(
    manager: Arc<Manager>,
    host: Arc<Host>,
    group: Group,
    program: PathBuf,
    root: PathBuf,
    queue: mpsc::Receiver<Event>,
) {
    let _done = MarkDone(Arc::clone(&host));
    let mut session = Session {
        manager, host, group,
        expected: None,
        seats: HashMap::new(),
        ready: false,
        silent: Duration::ZERO,
        ping: Duration::ZERO,
        high: Duration::ZERO,
        warned: false,
    };
    let verify = lock(&session.manager.provider).1.clone();
    let note = Arc::clone(&session.manager.note);
    let process = verify.map(|verify| verify(&program)).transpose().map_err(std::io::Error::other)
        .and_then(|expected| {
            session.expected = expected;
            Process::open(&program, &root, session.host.events.clone(), note)
        });
    let detail = match process {
        Ok(mut process) => {
            let exit = session.drive(&mut process, &queue);
            match exit {
                Exit::Empty(last) => {
                    process.bye();
                    drop(process);
                    last.tell(false, session.group.is_some(), "");
                    return;
                }
                Exit::Close => {
                    process.bye();
                    "Node host closed".to_owned()
                }
                Exit::Lost(detail) => detail.to_owned(),
            }
        }
        Err(error) => format!("Node 启动失败 / Node startup failed: {error}"),
    };
    let suspects = session.seats.values()
        .filter(|seat| seat.is_suspect())
        .map(|seat| Arc::clone(&seat.plugin))
        .collect();
    let affected = session.seats.values()
        .filter(|seat| seat.waiting.is_none() && !seat.stopped.load(Ordering::Acquire))
        .map(|seat| Arc::clone(&seat.plugin));
    session.manager.lost(&session.group, suspects, affected);
    if !lock(&session.manager.registry).closed {
        (session.manager.note)(detail.clone());
    }
    for (_, seat) in session.seats {
        seat.tell(true, session.group.is_some(), &detail);
    }
    for event in queue.try_iter() {
        if let Event::Load(_, request) = event {
            drop(request.ready.send(Err(Refusal::Failed(detail.clone()))));
        }
    }
}

impl Session {
    fn drive(&mut self, process: &mut Process, queue: &mpsc::Receiver<Event>) -> Exit {
        process.send(Frame::new(HELLO, 0, vec![VERSION]));
        let mut at = Instant::now();
        loop {
            if at.elapsed() >= CHECK {
                let elapsed = progress(at.elapsed());
                at = Instant::now();
                if let Some(exit) = self.tick(process, elapsed) {
                    return exit;
                }
            }
            let event = match queue.recv_timeout(CHECK.saturating_sub(at.elapsed())) {
                Ok(event) => event,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => return Exit::Close,
            };
            match event {
                Event::Lost => return Exit::Lost("Node process or pipe lost"),
                Event::Close => return Exit::Close,
                Event::Load(copy, request) => {
                    let mut seat = Seat::new(request);
                    if self.ready {
                        seat.load(copy, process);
                    }
                    self.seats.insert(copy, seat);
                }
                Event::Stop(copy) => {
                    let Some(seat) = self.seats.get_mut(&copy) else { continue };
                    if seat.waiting.is_none() {
                        seat.stop(copy, process);
                    } else if let Some(exit) = self.ended(copy) {
                        return exit;
                    }
                }
                Event::Turn(frame) => {
                    let Some(seat) = self.seats.get_mut(&frame.copy) else { continue };
                    if seat.stopping.is_none() {
                        if seat.turn.is_some() {
                            seat.fail(frame.copy, process, Fault::Code, "overlapping Node turns");
                        } else {
                            seat.turn = Some(Duration::ZERO);
                            process.send(frame);
                        }
                    }
                }
                Event::TooLarge(copy) => {
                    if let Some(seat) = self.seats.get_mut(&copy) {
                        seat.fail(copy, process, Fault::Oversize, "Node turn exceeds 4 MiB");
                    }
                }
                Event::Consumed(copy, size) => {
                    if self.seats.contains_key(&copy) {
                        process.send(Frame::new(CREDIT, copy, size.to_le_bytes().to_vec()));
                    }
                }
                Event::Up(frame) => {
                    if let Some(exit) = self.receive(process, frame) {
                        return exit;
                    }
                }
            }
        }
    }

    fn tick(&mut self, process: &mut Process, elapsed: Duration) -> Option<Exit> {
        if process.gone() {
            return Some(Exit::Lost("Node exited"));
        }
        self.silent += elapsed;
        if !self.ready {
            return (self.silent >= START).then_some(Exit::Lost("Node handshake timed out"));
        }
        if self.silent >= SILENT {
            return Some(Exit::Lost("Node heartbeat timed out"));
        }
        self.ping += elapsed;
        if self.ping >= BEAT {
            process.send(Frame::new(PING, 0, Vec::new()));
            self.ping = Duration::ZERO;
        }
        for (&copy, seat) in &mut self.seats {
            if let Some(stopping) = &mut seat.stopping {
                *stopping += elapsed;
                if *stopping >= TERMINATE {
                    return Some(Exit::Lost("Node Worker termination timed out"));
                }
            } else if let Some(turn) = &mut seat.turn {
                *turn += elapsed;
                if *turn >= UNANSWERED {
                    seat.fail(copy, process, Fault::Endless, "Node turn did not finish");
                }
            }
        }
        None
    }

    fn ended(&mut self, copy: u32) -> Option<Exit> {
        let seat = self.seats.remove(&copy)?;
        if self.manager.released(&self.group) {
            return Some(Exit::Empty(seat));
        }
        seat.tell(false, self.group.is_some(), "");
        None
    }

    fn receive(&mut self, process: &Process, frame: Frame) -> Option<Exit> {
        if !self.ready {
            let Ok(hello) = serde_json::from_slice::<Hello>(&frame.bytes) else {
                return Some(Exit::Lost("invalid Node handshake"));
            };
            let required = ["worker", "push", "credit", "bigint"];
            if frame.op != READY || frame.copy != 0 || hello.version != VERSION
                || hello.node.is_empty()
                || self.expected.as_ref().is_some_and(|(version, protocol)| {
                    version != &hello.node || *protocol != u32::from(hello.version)
                })
                || !required.iter().all(|name| hello.features.iter().any(|item| item == *name))
            {
                return Some(Exit::Lost("incompatible Node handshake"));
            }
            *lock(&self.host.usage) = Some(NodeUsage {
                pid: process.pid(),
                version: hello.node,
                rss_bytes: 0,
                heaps: HashMap::new(),
            });
            self.silent = Duration::ZERO;
            self.ready = true;
            for (&copy, seat) in &mut self.seats {
                seat.load(copy, process);
            }
            return None;
        }
        let copy = frame.copy;
        if frame.op == PONG && copy == 0 {
            let Ok(memory) = serde_json::from_slice::<Memory>(&frame.bytes) else {
                return Some(Exit::Lost("bad Node heartbeat"));
            };
            return self.memory(process, memory);
        }
        if frame.op == ENDED {
            return self.ended(copy);
        }
        let seat = self.seats.get_mut(&copy)?;
        if seat.stopped.load(Ordering::Acquire) {
            return None;
        }
        if frame.op == GONE {
            if seat.fault.is_none() {
                let gone = serde_json::from_slice::<Gone>(&frame.bytes).unwrap_or_else(|_| {
                    Gone::new(crate::serve::Why::Code, "bad Node failure")
                });
                let detail = app_kernel::redacted(&gone.detail, None);
                seat.fault = Some(Ending::Fault { fault: fault(gone.why), detail });
            }
            seat.stopping.get_or_insert(Duration::ZERO);
            return None;
        }
        if seat.stopping.is_some() {
            return None;
        }
        if frame.bytes.len() > LIMIT || frame.op == OVERSIZE {
            seat.fail(copy, process, Fault::Oversize, "Node answer exceeds 4 MiB");
            return None;
        }
        match frame.op {
            STOPPING => seat.stopping = Some(Duration::ZERO),
            LOG => seat.hears.log(app_kernel::redacted(&String::from_utf8_lossy(&frame.bytes), None)),
            ANSWER | PIECE | PUSH => {
                if frame.op != PUSH && seat.turn.is_none() {
                    seat.fail(copy, process, Fault::Code, "unexpected Node answer");
                    return None;
                }
                let last = frame.op == ANSWER;
                if last {
                    seat.turn = None;
                }
                let events = self.host.events.clone();
                let size = frame.bytes.len() as u32;
                let receipt = Box::new(move || drop(events.send(Event::Consumed(copy, size))));
                seat.hears.answer_with_receipt(frame.bytes, last, receipt);
            }
            _ => seat.fail(copy, process, Fault::Code, "bad Node frame"),
        }
        None
    }

    fn memory(&mut self, process: &Process, memory: Memory) -> Option<Exit> {
        let heaviest = heaviest_worker(&memory.heaps, |id, bytes| {
            self.seats.get(&id).is_some_and(|seat| {
                let floor = (u64::from(seat.memory_mb) << 20).min(SUSPECT_HEAP);
                bytes >= floor
                    && seat.stopping.is_none()
                    && !seat.stopped.load(Ordering::Acquire)
            })
        });
        if let Some(usage) = lock(&self.host.usage).as_mut() {
            usage.rss_bytes = memory.rss;
            usage.heaps = memory.heaps.into_iter().filter_map(|(id, bytes)| {
                Some((Arc::clone(&self.seats.get(&id)?.plugin), bytes))
            }).collect();
        }
        if memory.rss >= WARNING && !self.warned {
            (self.manager.note)("Node 占用超过 512 MiB / high Node memory use".into());
        }
        self.warned = memory.rss >= WARNING;
        if memory.rss >= CRITICAL {
            if self.high.is_zero() {
                for seat in self.seats.values() {
                    seat.hears.memory_pressure();
                }
            }
            self.high += self.silent.min(BEAT);
        } else {
            self.high = Duration::ZERO;
        }
        self.silent = Duration::ZERO;
        if self.high >= Duration::from_secs(5) {
            if let Some(copy) = heaviest
                && let Some(seat) = self.seats.get_mut(&copy)
            {
                seat.fail(copy, process, Fault::Memory, "Node RSS limit exceeded");
                self.high = Duration::ZERO;
                return None;
            }
            return Some(Exit::Lost("Node RSS limit exceeded"));
        }
        None
    }
}

fn is_suspect(stopped: bool, has_turn: bool, has_fault: bool, stopping: Option<Duration>) -> bool {
    has_fault
        || stopping.is_some_and(|elapsed| elapsed >= TERMINATE)
        || (!stopped && (has_turn || stopping.is_some()))
}

fn heaviest_worker(heaps: &HashMap<u32, u64>, eligible: impl Fn(u32, u64) -> bool) -> Option<u32> {
    heaps
        .iter()
        .filter(|(id, bytes)| **bytes > 0 && eligible(**id, **bytes))
        .max_by_key(|(_, bytes)| *bytes)
        .map(|(id, _)| *id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_late_supervisor_does_not_charge_sleep_to_the_host_or_worker() {
        assert_eq!(progress(CHECK), CHECK);
        assert_eq!(progress(Duration::from_secs(60)), Duration::ZERO);
    }

    #[test]
    fn scheduling_jitter_under_load_still_advances_watchdog() {
        assert_eq!(progress(Duration::from_millis(350)), CHECK * 2);
        assert_eq!(progress(Duration::from_secs(2)), CHECK * 2);
    }

    #[test]
    fn rss_limit_picks_the_heaviest_active_worker_before_killing_the_host() {
        let heaps = HashMap::from([(1, 10 << 20), (2, 400 << 20), (3, 70 << 20)]);
        let eligible = |_, bytes| bytes >= SUSPECT_HEAP;
        assert_eq!(heaviest_worker(&heaps, eligible), Some(2));
        assert_eq!(heaviest_worker(&heaps, |id, b| id != 2 && b >= SUSPECT_HEAP), Some(3));
        assert_eq!(heaviest_worker(&HashMap::from([(1, 10 << 20)]), eligible), None);
        assert_eq!(heaviest_worker(&heaps, |_, _| false), None);
        assert_eq!(heaviest_worker(&HashMap::from([(1, 0)]), |_, _| true), None);
    }

    #[test]
    fn stopped_worker_that_timed_out_or_faulted_remains_a_suspect() {
        assert!(is_suspect(true, false, false, Some(TERMINATE)));
        assert!(is_suspect(true, false, true, Some(Duration::from_millis(100))));
        assert!(!is_suspect(true, false, false, Some(Duration::from_millis(100))));
        assert!(!is_suspect(false, false, false, None));
        assert!(is_suspect(false, true, false, None));
    }
}
