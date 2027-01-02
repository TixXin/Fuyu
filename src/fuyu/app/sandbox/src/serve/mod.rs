mod fence;
mod files;
#[cfg(not(windows))]
mod mac;
mod machine;
mod output;
mod places;
mod seat;
mod stop;
mod tape;
mod veil;
mod wasi;
#[cfg(windows)]
mod win;

#[cfg(not(windows))]
use mac as os;
#[cfg(windows)]
use win as os;

pub use tape::{Replayed, replay};

pub(crate) use machine::{Gone, Load, Why};

use std::{
    collections::HashMap,
    io::{BufReader, Result},
    process::{Command, Stdio},
    sync::{Arc, mpsc as std_mpsc},
    time::Duration,
};

use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;

use crate::frame::{BYE, ENDED, Frame, GONE, HELLO, LOAD, OVERSIZE, STOP, TURN};
use seat::{Seat, Turn, drive, wake};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reopen {
    pub program: String,
    pub args: Vec<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub(crate) struct Hello {
    pub reopen: Option<Reopen>,
}

struct Guest {
    inbox: mpsc::UnboundedSender<Turn>,
    seat: Arc<Seat>,
}

fn write_up(queue: std_mpsc::Receiver<Frame>) {
    let mut out = std::io::stdout().lock();
    while let Ok(frame) = queue.recv() {
        if frame.write(&mut out).is_err() {
            break;
        }
    }
}

fn read_down(feed: mpsc::UnboundedSender<Frame>) {
    let mut input = BufReader::new(std::io::stdin().lock());
    let mut hello = Hello::default();
    loop {
        match Frame::read(&mut input) {
            Ok(frame) if frame.op == HELLO => {
                hello = serde_json::from_slice(&frame.bytes).unwrap_or_default();
            }
            Ok(frame) if frame.op == BYE => return,
            Ok(frame) => {
                if feed.send(frame).is_err() {
                    return;
                }
            }
            Err(_) => {
                if let Some(reopen) = hello.reopen {
                    reopen_main(&reopen);
                }
                std::process::exit(0);
            }
        }
    }
}

fn reopen_main(reopen: &Reopen) {
    let started = Command::new(&reopen.program)
        .args(&reopen.args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
    drop(started);
}

pub fn serve() -> Result<()> {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .max_blocking_threads(512)
        .enable_time()
        .build()?;
    let out = runtime.block_on(run());
    runtime.shutdown_timeout(Duration::from_millis(200));
    out
}

async fn run() -> Result<()> {
    let (up, queue) = std_mpsc::channel::<Frame>();
    let writer = std::thread::Builder::new()
        .name("up".into())
        .spawn(move || write_up(queue))?;
    let (feed, mut frames) = mpsc::unbounded_channel::<Frame>();
    std::thread::Builder::new()
        .name("down".into())
        .spawn(move || read_down(feed))?;
    let mut guests: HashMap<u32, Guest> = HashMap::new();
    while let Some(frame) = frames.recv().await {
        let copy = frame.copy;
        match frame.op {
            LOAD => {
                let Ok(load) = serde_json::from_slice::<Load>(&frame.bytes) else {
                    refuse(&up, copy, Why::Load, "bad load order");
                    drop(up.send(Frame::new(ENDED, copy, Vec::new())));
                    continue;
                };
                let (inbox, turns) = mpsc::unbounded_channel();
                let seat = Arc::new(Seat::new(up.clone(), copy));
                tokio::spawn(drive(Arc::clone(&seat), Arc::new(load), turns));
                guests.insert(copy, Guest { inbox, seat });
            }
            TURN if frame.bytes.len() >= 4 => {
                let (count, batch) = frame.bytes.split_at(4);
                let messages = u32::from_le_bytes([count[0], count[1], count[2], count[3]]);
                if let Some(guest) = guests.get(&copy) {
                    drop(guest.inbox.send(Turn {
                        messages,
                        batch: batch.to_vec(),
                    }));
                }
            }
            STOP => stop(guests.remove(&copy)),
            OVERSIZE => {
                let detail = frame.oversize("what it was given in one turn");
                refuse(&up, copy, Why::Oversize, &detail);
                stop(guests.remove(&copy));
            }
            _ => {}
        }
    }
    let mut finishing = Vec::new();
    for (_, guest) in guests.drain() {
        let seat = Arc::clone(&guest.seat);
        stop(Some(guest));
        finishing.push(seat);
    }
    let by = tokio::time::Instant::now() + Duration::from_secs(2);
    let mut all_ended = true;
    for seat in finishing {
        let left = by.saturating_duration_since(tokio::time::Instant::now());
        if left.is_zero() || !seat.stop.ended_within(left).await {
            all_ended = false;
            break;
        }
    }
    drop(up);
    if all_ended {
        let _ = writer.join();
    }
    Ok(())
}

fn refuse(up: &std_mpsc::Sender<Frame>, copy: u32, why: Why, detail: &str) {
    let gone = serde_json::to_vec(&Gone::new(why, detail)).unwrap_or_default();
    drop(up.send(Frame::new(GONE, copy, gone)));
}

fn stop(guest: Option<Guest>) {
    if let Some(guest) = guest {
        guest.seat.stop.leave();
        tokio::spawn(wake(guest.seat));
    }
}
