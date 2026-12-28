mod gesture;
mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    collections::BTreeMap,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicU64, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, hold},
    poll::Poller,
    subscription::Subscription,
};
use fuyu_system_desktop::windows::Bounds;
use fuyu_system_input::{
    pointer::{MAX_DELAY_MS, MoveWatch, PointerAt, Region, RegionCrossed, SetRegions},
    selection::Picked,
};

pub use gesture::{Gesture, Gestures};
pub use service::PointerService;

const POLL: Duration = Duration::from_millis(25);
const LOOK_EVERY: Duration = Duration::from_millis(500);
const SETTLE: Duration = Duration::from_millis(80);
const SLACK: i32 = 48;

pub trait Mouse: Send + Sync + 'static {
    fn read(&self) -> Option<PointerAt>;
    fn double_click(&self) -> Duration;

    fn is_over_ours(&self, _x: i32, _y: i32) -> bool {
        false
    }
}

#[derive(Clone, Debug, Default)]
pub struct Cover {
    pub locked: bool,
    pub screens: Vec<Bounds>,
}

impl Cover {
    fn hides(&self, x: i32, y: i32) -> bool {
        self.locked || self.screens.iter().any(|screen| within(screen, x, y, 0))
    }
}

pub type Look = Arc<dyn Fn() -> Cover + Send + Sync>;
pub type Reader = Arc<dyn Fn(Gesture) -> Option<Picked> + Send + Sync>;

type Sent<T> = Vec<(Arc<Out<T>>, T)>;

struct Listener<T> {
    owner: String,
    out: Arc<Out<T>>,
}

struct Watched {
    region: Region,
    inside: bool,
    turning: Option<Instant>,
}

impl Watched {
    fn turn(&mut self, inside: bool, now: Instant) -> Option<bool> {
        if inside == self.inside {
            self.turning = None;
            return None;
        }
        let since = *self.turning.get_or_insert(now);
        let wait = if inside {
            self.region.enter_delay_ms
        } else {
            self.region.leave_delay_ms
        };
        if now.duration_since(since) < Duration::from_millis(wait.min(MAX_DELAY_MS).into()) {
            return None;
        }
        self.turning = None;
        self.inside = inside;
        Some(inside)
    }
}

struct Mover {
    listener: Listener<PointerAt>,
    every: Duration,
    last: Option<(PointerAt, Instant)>,
}

impl Mover {
    fn moved_to(&mut self, at: PointerAt, now: Instant) -> bool {
        let Some((last, sent)) = self.last else {
            self.last = Some((at, now));
            return false;
        };
        let due = now.duration_since(sent) + POLL / 2 >= self.every;
        let moved = (last.x, last.y) != (at.x, at.y) && due;
        if moved {
            self.last = Some((at, now));
        }
        moved
    }
}

#[derive(Default)]
struct Step {
    crossed: Sent<RegionCrossed>,
    moved: Sent<PointerAt>,
    gesture: Option<Gesture>,
}

#[derive(Default)]
struct State {
    next: u64,
    regions: BTreeMap<String, Vec<Watched>>,
    crossing: BTreeMap<u64, Listener<RegionCrossed>>,
    moving: BTreeMap<u64, Mover>,
    picking: BTreeMap<u64, Listener<Picked>>,
    gestures: Gestures,
    cover: Cover,
    looked: Option<Instant>,
    poll: Option<Subscription>,
}

impl State {
    fn watches_places(&self) -> bool {
        let crossed = |listener: &Listener<_>| self.regions.contains_key(&listener.owner);
        !self.moving.is_empty() || self.crossing.values().any(crossed)
    }

    fn is_wanted(&self) -> bool {
        !self.picking.is_empty() || self.watches_places()
    }

    fn forget_unheard(&mut self) {
        for (owner, watched) in &mut self.regions {
            if self.crossing.values().all(|listener| &listener.owner != owner) {
                for region in watched {
                    region.inside = false;
                    region.turning = None;
                }
            }
        }
        if self.picking.is_empty() {
            self.gestures = Gestures::default();
        }
    }

    fn step(&mut self, at: PointerAt, now: Instant, double: Duration) -> Step {
        let mut step = Step::default();
        let hidden = self.cover.hides(at.x, at.y);
        for (owner, watched) in &mut self.regions {
            let outs: Vec<_> = self
                .crossing
                .values()
                .filter(|listener| &listener.owner == owner)
                .map(|listener| Arc::clone(&listener.out))
                .collect();
            if outs.is_empty() {
                continue;
            }
            for region in watched {
                let inside = !hidden && region.region.contains(at.x, at.y);
                let Some(entered) = region.turn(inside, now) else {
                    continue;
                };
                let event = RegionCrossed::new(region.region.id.clone(), entered, at.x, at.y)
                    .with_left_down(at.left_down);
                let each = outs.iter().map(|out| (Arc::clone(out), event.clone()));
                step.crossed.extend(each);
            }
        }
        if !hidden {
            for mover in self.moving.values_mut() {
                if mover.moved_to(at, now) {
                    step.moved.push((Arc::clone(&mover.listener.out), at));
                }
            }
        }
        if !self.picking.is_empty() {
            step.gesture = self.gestures.feed(at, now, double);
        }
        step
    }
}

pub struct Pointer {
    mouse: Arc<dyn Mouse>,
    look: Look,
    reader: Reader,
    poller: Poller,
    latest: AtomicU64,
    state: Mutex<State>,
}

impl Pointer {
    pub fn new(mouse: Arc<dyn Mouse>, look: Look, reader: Reader, poller: Poller) -> Arc<Self> {
        Arc::new(Self {
            mouse,
            look,
            reader,
            poller,
            latest: AtomicU64::new(0),
            state: Mutex::default(),
        })
    }

    pub fn set_regions(self: &Arc<Self>, owner: &str, request: SetRegions) -> Result<()> {
        request
            .check()
            .map_err(|failure| Error::invalid(failure.message))?;
        self.change(|state| {
            let mut before = state.regions.remove(owner).unwrap_or_default();
            let watched: Vec<Watched> = request
                .regions
                .into_iter()
                .map(|region| {
                    let at = before.iter().position(|old| old.region.id == region.id);
                    let kept = at.map(|index| before.swap_remove(index));
                    Watched {
                        inside: kept.as_ref().is_some_and(|old| old.inside),
                        turning: kept.and_then(|old| old.turning),
                        region,
                    }
                })
                .collect();
            if !watched.is_empty() {
                state.regions.insert(owner.to_owned(), watched);
            }
        });
        Ok(())
    }

    pub fn watch_regions(self: &Arc<Self>, owner: &str, out: Out<RegionCrossed>) -> Flow {
        let listener = listener(owner, out);
        self.listen(
            |state, id| {
                state.crossing.insert(id, listener);
            },
            |state, id| {
                state.crossing.remove(&id);
            },
        )
    }

    pub fn watch_moved(
        self: &Arc<Self>,
        owner: &str,
        watch: MoveWatch,
        out: Out<PointerAt>,
    ) -> Flow {
        let mover = Mover {
            listener: listener(owner, out),
            every: Duration::from_millis(watch.effective_throttle_ms().into()),
            last: None,
        };
        self.listen(
            |state, id| {
                state.moving.insert(id, mover);
            },
            |state, id| {
                state.moving.remove(&id);
            },
        )
    }

    pub fn watch_picked(self: &Arc<Self>, owner: &str, out: Out<Picked>) -> Flow {
        let listener = listener(owner, out);
        self.listen(
            |state, id| {
                state.picking.insert(id, listener);
            },
            |state, id| {
                state.picking.remove(&id);
            },
        )
    }

    pub fn release(self: &Arc<Self>, owner: &str) {
        self.change(|state| {
            state.regions.remove(owner);
            state.crossing.retain(|_, listener| listener.owner != owner);
            state.moving.retain(|_, mover| mover.listener.owner != owner);
            state.picking.retain(|_, listener| listener.owner != owner);
        });
    }

    pub fn is_polling(&self) -> bool {
        self.lock().poll.is_some()
    }

    fn listen(
        self: &Arc<Self>,
        add: impl FnOnce(&mut State, u64) + Send + 'static,
        remove: impl FnOnce(&mut State, u64) + Send + 'static,
    ) -> Flow {
        let pointer = Arc::clone(self);
        hold(move || {
            let id = pointer.change(|state| {
                state.next += 1;
                add(state, state.next);
                state.next
            });
            Ok(Subscription::new(move || {
                pointer.change(|state| remove(state, id));
            }))
        })
    }

    fn change<T>(self: &Arc<Self>, change: impl FnOnce(&mut State) -> T) -> T {
        let (changed, stopped) = {
            let mut state = self.lock();
            let changed = change(&mut state);
            state.forget_unheard();
            (changed, self.keep_polling(&mut state))
        };
        drop(stopped);
        changed
    }

    fn keep_polling(self: &Arc<Self>, state: &mut State) -> Option<Subscription> {
        if !state.is_wanted() {
            state.looked = None;
            state.cover = Cover::default();
            return state.poll.take();
        }
        if state.poll.is_none() {
            let weak = Arc::downgrade(self);
            state.poll = Some(self.poller.add(Duration::ZERO, move || {
                weak.upgrade()?.tick();
                Some(POLL)
            }));
        }
        None
    }

    fn tick(self: &Arc<Self>) {
        let Some(at) = self.mouse.read() else {
            return;
        };
        let now = Instant::now();
        let stale = {
            let state = self.lock();
            let old = |looked| now.duration_since(looked) >= LOOK_EVERY;
            state.watches_places() && state.looked.is_none_or(old)
        };
        if stale {
            let cover = (self.look)();
            let mut state = self.lock();
            state.cover = cover;
            state.looked = Some(now);
        }
        let double = self.mouse.double_click();
        let step = self.lock().step(at, now, double);
        for (out, event) in step.crossed {
            let _ = out.send(&event);
        }
        for (out, at) in step.moved {
            let _ = out.send(&at);
        }
        if let Some(gesture) = step.gesture {
            self.read_picked(gesture);
        }
    }

    fn read_picked(self: &Arc<Self>, gesture: Gesture) {
        if self.mouse.is_over_ours(gesture.to.0, gesture.to.1) {
            return;
        }
        let ticket = self.latest.fetch_add(1, Ordering::SeqCst) + 1;
        let pointer = Arc::clone(self);
        let spawned = thread::Builder::new()
            .name("pointer-picked".into())
            .spawn(move || pointer.deliver(gesture, ticket));
        if let Err(error) = spawned {
            eprintln!("failed to read what was selected with the mouse: {error}");
        }
    }

    fn deliver(&self, gesture: Gesture, ticket: u64) {
        thread::sleep(SETTLE);
        let is_latest = || self.latest.load(Ordering::SeqCst) == ticket;
        if !is_latest() {
            return;
        }
        let read = (self.reader)(gesture);
        let Some(picked) = read.filter(|picked| fits(gesture, picked.at.bounds)) else {
            return;
        };
        if !is_latest() {
            return;
        }
        let outs: Vec<_> = self
            .lock()
            .picking
            .values()
            .map(|listener| Arc::clone(&listener.out))
            .collect();
        for out in outs {
            let _ = out.send(&picked);
        }
    }

    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

fn listener<T>(owner: &str, out: Out<T>) -> Listener<T> {
    Listener {
        owner: owner.to_owned(),
        out: Arc::new(out),
    }
}

fn within(area: &Bounds, x: i32, y: i32, slack: i32) -> bool {
    let inside = |at: i32, from: i32, size: i32| {
        let (at, from, slack) = (i64::from(at), i64::from(from), i64::from(slack));
        at >= from - slack && at < from + i64::from(size) + slack
    };
    inside(x, area.x, area.width) && inside(y, area.y, area.height)
}

fn fits(gesture: Gesture, bounds: Option<Bounds>) -> bool {
    bounds.is_none_or(|area| {
        [gesture.from, gesture.to]
            .into_iter()
            .any(|(x, y)| within(&area, x, y, SLACK))
    })
}

#[cfg(test)]
mod tests;
