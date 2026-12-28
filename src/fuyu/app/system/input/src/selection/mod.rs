mod copy;
#[cfg(any(windows, test))]
mod keys;
mod lane;
mod port;
mod service;
mod target;

#[cfg(windows)]
mod clipboard;
#[cfg(windows)]
pub(crate) mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
pub(crate) mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use fuyu_system_input::selection::{Bounds, Selection};

use copy::{copy_through, finish, meaningful, refusal, resume};
use lane::Lane;
pub use port::{ClipboardPort, Source};
use port::{Copied, CopiedSelection, SystemClock, Unfinished};
pub use service::SelectionsService;
pub use target::{CopyKeys, Front, Program, Reach};

const WAIT: Duration = Duration::from_millis(450);
const POLL: Duration = Duration::from_millis(40);
const ANSWER_LIMIT: Duration = Duration::from_millis(3_000);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Accessible {
    Text(String),
    Protected,
    Empty,
    Missing,
}

pub trait Desk: Send + Sync + 'static {
    type Clipboard: ClipboardPort<Saved: Send> + Send + 'static;

    fn front(&self) -> Front;
    fn program(&self, front: Front) -> Program;
    fn reach(&self, front: Front) -> Reach;
    fn accessible(&self) -> Accessible;

    fn highlighted(&self) -> (Accessible, Option<Bounds>) {
        (self.accessible(), None)
    }

    fn clipboard(&self, front: Front, takes_unrecorded: bool) -> Self::Clipboard;
    fn send_copy(&self, keys: CopyKeys);

    fn may_send_keys(&self) -> bool {
        true
    }

    fn release_keys(&self) {}
}

type Saved<D> = <<D as Desk>::Clipboard as ClipboardPort>::Saved;
type Resting<D> = (<D as Desk>::Clipboard, Unfinished<Saved<D>>);

pub struct Selections<D: Desk> {
    desk: Arc<D>,
    lane: Arc<Lane<Resting<D>>>,
}

impl<D: Desk> Selections<D> {
    pub fn new(desk: D) -> Self {
        Self {
            desk: Arc::new(desk),
            lane: Arc::new(Lane::new()),
        }
    }

    pub fn get(&self) -> Selection {
        let front = self.desk.front();
        let program = self.desk.program(front);
        if program.keeps_secrets() {
            return Selection::Nothing;
        }
        let keys = target::copy_keys(&program);
        match self.desk.accessible() {
            Accessible::Text(text) => return Selection::text(text),
            Accessible::Protected => return Selection::Nothing,
            Accessible::Empty if keys != CopyKeys::Standard => return Selection::Nothing,
            Accessible::Empty | Accessible::Missing => {}
        }
        if !self.desk.may_send_keys() {
            return Selection::Unpermitted;
        }
        let reach = self.desk.reach(front);
        if reach == Reach::Elevated {
            return Selection::Elevated;
        }
        match self.copy(front, keys, program.is_browser()) {
            Copied::Done(CopiedSelection {
                copied: Some(text), ..
            }) if meaningful(&text) => Selection::text(text),
            Copied::Done(_) if reach == Reach::Unsure => Selection::Elevated,
            Copied::Done(_) | Copied::Dropped => Selection::Nothing,
            Copied::Unsaved => Selection::Unsaved,
            Copied::Busy => Selection::Busy,
        }
    }

    pub fn highlighted(&self) -> Option<(String, Option<Bounds>)> {
        let front = self.desk.front();
        if front.process == std::process::id() || self.desk.program(front).keeps_secrets() {
            return None;
        }
        match self.desk.highlighted() {
            (Accessible::Text(text), bounds) => Some((text, bounds)),
            _ => None,
        }
    }

    fn copy(&self, front: Front, keys: CopyKeys, takes_unrecorded: bool) -> Copied {
        let Some((turn, resting)) = self.lane.claim() else {
            return Copied::Busy;
        };
        let (answer, answered) = mpsc::channel();
        let desk = Arc::clone(&self.desk);
        let worker = thread::Builder::new()
            .name("selection-copy".into())
            .spawn(move || {
                let mut port = desk.clipboard(front, takes_unrecorded);
                let mut clock = SystemClock(Instant::now());
                desk.release_keys();
                let refused = |taken| {
                    let now = desk.front();
                    let allowed = !desk.program(now).keeps_secrets();
                    refusal(taken, now == front, desk.reach(front), allowed)
                };
                let resumed = resting.and_then(|(mut port, left)| resume(&mut port, left));
                let send = || desk.send_copy(keys);
                let (copied, unfinished) =
                    copy_through(&mut port, &mut clock, resumed, refused, send, WAIT, POLL);
                turn.start_finishing();
                let _ = answer.send(copied);
                let left = unfinished.and_then(|unfinished| {
                    finish(&mut port, &mut clock, unfinished, || turn.is_wanted(), POLL)
                });
                turn.end(left.map(|left| (port, left)));
            });
        if let Err(error) = worker {
            eprintln!("failed to start copying a selection: {error}");
            return Copied::Dropped;
        }
        answered
            .recv_timeout(ANSWER_LIMIT)
            .unwrap_or(Copied::Unsaved)
    }
}

fn enclosing(rectangles: &[f64]) -> Option<Bounds> {
    let edges = rectangles
        .as_chunks::<4>()
        .0
        .iter()
        .filter(|side| side.iter().all(|value| value.is_finite()) && side[2] > 0.0 && side[3] > 0.0)
        .map(|side| [side[0], side[1], side[0] + side[2], side[1] + side[3]])
        .reduce(|one, other| {
            [
                one[0].min(other[0]),
                one[1].min(other[1]),
                one[2].max(other[2]),
                one[3].max(other[3]),
            ]
        })?;
    let [left, top, right, bottom] = edges;
    Some(Bounds::new(
        left.floor() as i32,
        top.floor() as i32,
        (right - left).ceil() as i32,
        (bottom - top).ceil() as i32,
    ))
}

#[cfg(test)]
mod copy_tests;
#[cfg(test)]
mod tests;
