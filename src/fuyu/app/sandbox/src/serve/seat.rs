use std::{
    sync::{Arc, Mutex, PoisonError, mpsc as std_mpsc},
    time::{Duration, Instant},
};

use tokio::{sync::mpsc, task::JoinHandle};

use super::{
    machine::{Fell, Gone, Load, Machine, Why},
    stop::{Running, Stop},
    tape::Tape,
    wasi::{self, LINE_LIMIT, Tell, Waiting},
};
use crate::{
    GRACE,
    frame::{ANSWER, ENDED, Frame, GONE, LOG, OPENED, PIECE},
};

const TURN_TIMEOUT: Duration = Duration::from_secs(30);

enum Watch<T> {
    Done(T),
    TimedOut { detail: String, run: JoinHandle<T> },
    Panicked,
}

pub struct Seat {
    running: Running,
    pub waiting: Waiting,
    pub stop: Arc<Stop>,
    up: std_mpsc::Sender<Frame>,
    copy: u32,
}

pub struct Turn {
    pub messages: u32,
    pub batch: Vec<u8>,
}

impl Seat {
    pub fn new(up: std_mpsc::Sender<Frame>, copy: u32) -> Self {
        Self {
            running: Running::default(),
            waiting: Waiting::new(Mutex::new(None)),
            stop: Arc::default(),
            up,
            copy,
        }
    }

    fn send(&self, op: u8, bytes: Vec<u8>) {
        drop(self.up.send(Frame::new(op, self.copy, bytes)));
    }

    pub fn teller(&self) -> Tell {
        let (up, copy) = (self.up.clone(), self.copy);
        Box::new(move |path| drop(up.send(Frame::new(OPENED, copy, path.into_bytes()))))
    }

    fn say(&self, text: String) {
        self.send(LOG, text.into_bytes());
    }

    fn stuck_on(&self) -> Option<String> {
        let waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        waiting.as_ref().map(|(call, what, since)| {
            format!("{call} {what} for {} ms", since.elapsed().as_millis())
        })
    }

    async fn watch_within<T>(
        &self,
        mut run: JoinHandle<T>,
        limit: Option<Duration>,
    ) -> Watch<T> {
        let began = Instant::now();
        let mut warned = false;
        let joined = loop {
            let step = match limit {
                Some(limit) => {
                    let Some(left) = limit.checked_sub(began.elapsed()) else {
                        let inside = self
                            .stuck_on()
                            .unwrap_or_else(|| "its own code".to_owned());
                        self.stop.leave();
                        self.stop.force();
                        let detail = format!(
                            "it did not finish within {} s, inside: {inside}",
                            limit.as_secs()
                        );
                        return Watch::TimedOut { detail, run };
                    };
                    left.min(Duration::from_secs(1))
                }
                None => Duration::from_secs(1),
            };
            match tokio::time::timeout(step, &mut run).await {
                Ok(joined) => break joined,
                Err(_) if !warned && began.elapsed() >= Duration::from_secs(1) => {
                    warned = true;
                    let inside = self
                        .stuck_on()
                        .unwrap_or_else(|| "its own code".to_owned());
                    self.say(format!("still running after 1 s, inside: {inside}"));
                }
                Err(_) => {}
            }
        };
        if warned {
            self.say(format!(
                "came back after {} ms",
                began.elapsed().as_millis()
            ));
        }
        match joined {
            Ok(value) => Watch::Done(value),
            Err(_) => Watch::Panicked,
        }
    }

    fn give(&self, mut pieces: Vec<Vec<u8>>) {
        let last = pieces.pop().unwrap_or_else(|| b"[]".to_vec());
        for piece in pieces {
            self.send(PIECE, piece);
        }
        self.send(ANSWER, last);
    }

    fn fall(&self, mut gone: Gone, panic: Option<String>) {
        if gone.why == Why::Code
            && let Some(line) = panic
        {
            gone.detail = line;
        }
        gone.detail
            .truncate(gone.detail.floor_char_boundary(LINE_LIMIT));
        self.send(GONE, serde_json::to_vec(&gone).unwrap_or_default());
    }
}

fn panic_in(lines: &[String]) -> Option<String> {
    let from = lines
        .iter()
        .rposition(|line| line.contains(" panicked at "))?;
    let said: Vec<&str> = lines[from..]
        .iter()
        .map(|line| line.strip_prefix("stderr: ").unwrap_or(line))
        .take_while(|line| !line.starts_with("note:"))
        .collect();
    Some(said.join(" "))
}

fn step(
    seat: &Seat,
    load: &Load,
    machine: &mut Option<Machine>,
    turn: &Turn,
) -> Result<Vec<Vec<u8>>, Fell> {
    if machine.is_none() {
        let tape = load.tape.as_deref().map(|path| Tape::record(path, load));
        let mut tape = tape
            .transpose()
            .unwrap_or_else(|error| {
                seat.say(format!("this run is not recorded: {error}"));
                None
            })
            .unwrap_or_default();
        let made = match Machine::new(load, seat, Tape::Off) {
            Ok(mut made) => {
                *made.tape() = tape;
                made
            }
            Err(gone) => {
                tape.gone(&gone);
                return Err(gone.into());
            }
        };
        machine.insert(made).begin()?;
    }
    match machine {
        Some(machine) if !seat.stop.leaving() => machine.turn(turn.messages, &turn.batch),
        _ => Err(Gone::new(Why::Code, "stopped").into()),
    }
}

pub async fn drive(seat: Arc<Seat>, load: Arc<Load>, mut inbox: mpsc::UnboundedReceiver<Turn>) {
    let mut machine: Option<Machine> = None;
    let mut fallen = None;
    let mut stuck_run = None;
    while let Some(turn) = inbox.recv().await {
        if seat.stop.leaving() {
            break;
        }
        let (own, load, held) = (Arc::clone(&seat), Arc::clone(&load), machine.take());
        let run = tokio::task::spawn_blocking(move || {
            let _here = own.running.enter();
            let mut machine = held;
            let out = step(&own, &load, &mut machine, &turn);
            (machine, out)
        });
        let (back, out) = match seat.watch_within(run, Some(TURN_TIMEOUT)).await {
            Watch::Done(result) => result,
            Watch::TimedOut { detail, run } => {
                stuck_run = Some(run);
                fallen = Some((Gone::new(Why::Endless, detail), None));
                break;
            }
            Watch::Panicked => {
                fallen = Some((Gone::new(Why::Code, "the host side panicked"), None));
                break;
            }
        };
        machine = back;
        let lines = machine
            .as_mut()
            .map(|machine| {
                if out.is_err() || seat.stop.leaving() {
                    machine.finish_lines()
                } else {
                    machine.take_lines()
                }
            })
            .unwrap_or_default();
        let panic = panic_in(&lines);
        for line in lines {
            seat.say(line);
        }
        if seat.stop.leaving() {
            break;
        }
        match out {
            Ok(pieces) => seat.give(pieces),
            Err(Fell { pieces, gone }) => {
                for piece in pieces {
                    seat.send(PIECE, piece);
                }
                if let Some(machine) = &mut machine {
                    machine.tape().gone(&gone);
                }
                fallen = Some((gone, panic));
                break;
            }
        }
    }
    drop(inbox);
    if let Some(machine) = &mut machine {
        for line in machine.finish_lines() {
            seat.say(line);
        }
    }
    let clean = fallen.is_none();
    if let Some((gone, panic)) = fallen {
        seat.fall(gone, panic);
        seat.stop.leave();
        tokio::spawn(wake(Arc::clone(&seat)));
    }
    if let Some(run) = stuck_run
        && let Ok((back, _)) = run.await
    {
        machine = back;
    }
    let own = Arc::clone(&seat);
    let closing = tokio::task::spawn_blocking(move || {
        let _here = own.running.enter();
        wasi::during(
            &own.waiting,
            "close",
            "everything it had open".to_owned(),
            || drop(machine),
        );
        if let Some(path) = load.tape.as_ref().filter(|_| clean) {
            let _ = std::fs::remove_file(path);
        }
    });
    let _ = seat.watch_within(closing, None).await;
    seat.send(ENDED, Vec::new());
    seat.stop.finish();
}

pub async fn wake(seat: Arc<Seat>) {
    if !seat.stop.forced() && seat.stop.ended_within(GRACE).await {
        return;
    }
    seat.stop.force();
    let mut pause = Duration::from_millis(10);
    while !seat.stop.over() {
        let own = Arc::clone(&seat);
        drop(tokio::task::spawn_blocking(move || own.running.interrupt()).await);
        tokio::time::sleep(pause).await;
        pause = (pause * 2).min(Duration::from_secs(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test(flavor = "multi_thread")]
    async fn watch_within_times_out_a_blocked_turn_and_forces_stop() {
        let (up, _rx) = std_mpsc::channel();
        let seat = Arc::new(Seat::new(up, 1));
        let stop = Arc::clone(&seat.stop);
        let waiting = Arc::clone(&seat.waiting);
        let run = tokio::task::spawn_blocking(move || {
            wasi::during(&waiting, "fd_read", "blocked".to_owned(), || {
                stop.rest(Duration::from_secs(60));
            });
            42
        });
        let began = Instant::now();
        match seat.watch_within(run, Some(Duration::from_millis(80))).await {
            Watch::TimedOut { detail, run } => {
                assert!(detail.contains("fd_read") || detail.contains("its own code"), "{detail}");
                assert!(seat.stop.leaving() && seat.stop.forced());
                assert_eq!(run.await.unwrap(), 42);
            }
            Watch::Done(_) => panic!("blocked turn should have timed out"),
            Watch::Panicked => panic!("blocked turn panicked"),
        }
        assert!(began.elapsed() < Duration::from_secs(5));
    }
}
