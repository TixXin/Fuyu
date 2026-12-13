use std::{
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use serde::Serialize;

use super::{
    notice_pause::NoticePause,
    reminders::{Reminder, ReminderAction, ReminderQueue, ToastChange},
};

const LONGEST_WAIT_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct World {
    pub(crate) island_open: bool,
    pub(crate) covered: bool,
    pub(crate) quiet: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub(crate) struct IslandReminders {
    reminders: Vec<Reminder>,
    held: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Step {
    publish: Option<IslandReminders>,
    toasts: Vec<ToastChange>,
    wait: Option<Duration>,
}

pub(crate) trait Desk: Send + 'static {
    fn world(&self) -> World;
    fn publish(&self, view: &IslandReminders);
    fn show_toast(&self, reminder: &Reminder);
    fn close_toast(&self, id: &str);
}

#[derive(Debug, Default)]
pub(crate) struct Outlet {
    queue: ReminderQueue,
    pause: Option<NoticePause>,
    published: Option<IslandReminders>,
    rung: bool,
}

static OUTLET: Mutex<Outlet> = Mutex::new(Outlet { queue: ReminderQueue::new(), pause: None, published: None, rung: false });
static BELL: Condvar = Condvar::new();

impl Outlet {
    fn paused(&self, now: i64) -> bool {
        self.pause.as_ref().is_some_and(|pause| pause.active(now))
    }

    fn view(&self, world: World, now: i64) -> IslandReminders {
        let reminders: Vec<Reminder> = self.queue.shown().iter().filter(|reminder| !reminder.drawn_by_island()).cloned().collect();
        IslandReminders { held: !reminders.is_empty() && (world.covered || self.paused(now)), reminders }
    }

    fn step(&mut self, world: World, now: i64) -> Step {
        self.queue.bring_back(now);
        let (publish, toasts) = if world.island_open {
            let view = self.view(world, now);
            let publish = (self.published.as_ref() != Some(&view)).then(|| view.clone());
            self.published = Some(view);
            (publish, self.queue.take_back_toasts())
        } else {
            self.published = None;
            let held = world.quiet || self.paused(now);
            (None, self.queue.toasts(held))
        };
        let pause_ends = self.pause.as_ref().and_then(NoticePause::ends_at).filter(|at| *at > now && !self.queue.shown().is_empty());
        let wait = self.queue.next_snooze().into_iter().chain(pause_ends).min().map(|at| Duration::from_millis((at - now).clamp(0, LONGEST_WAIT_MS).unsigned_abs()));
        Step { publish, toasts, wait }
    }
}

fn lock() -> MutexGuard<'static, Outlet> {
    OUTLET.lock().unwrap_or_else(PoisonError::into_inner)
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

fn ring(mut outlet: MutexGuard<'static, Outlet>) {
    outlet.rung = true;
    drop(outlet);
    BELL.notify_one();
}

pub(crate) fn start(pause: Option<NoticePause>, desk: impl Desk) {
    lock().pause = pause;
    let spawned = std::thread::Builder::new().name("fuyu-reminders".into()).spawn(move || run(&desk));
    if let Err(error) = spawned {
        eprintln!("reminders will not be shown: {error}");
    }
}

fn run(desk: &impl Desk) {
    loop {
        lock().rung = false;
        let world = desk.world();
        let step = lock().step(world, now());
        if let Some(view) = &step.publish {
            desk.publish(view);
        }
        for change in &step.toasts {
            match change {
                ToastChange::Show(reminder) => desk.show_toast(reminder),
                ToastChange::Close(id) => desk.close_toast(id),
            }
        }
        let outlet = lock();
        match step.wait {
            Some(wait) => drop(BELL.wait_timeout_while(outlet, wait, |outlet| !outlet.rung).unwrap_or_else(PoisonError::into_inner)),
            None => drop(BELL.wait_while(outlet, |outlet| !outlet.rung).unwrap_or_else(PoisonError::into_inner)),
        }
    }
}

pub(crate) fn push(reminder: Reminder) {
    let mut outlet = lock();
    outlet.queue.push(reminder);
    ring(outlet);
}

pub(crate) fn replace_source(source: &str, reminders: Vec<Reminder>) {
    let mut outlet = lock();
    outlet.queue.replace_source(source, reminders);
    ring(outlet);
}

pub(crate) fn act(id: &str, action: ReminderAction) -> bool {
    let mut outlet = lock();
    let acted = outlet.queue.act(id, action, now());
    if acted {
        ring(outlet);
    }
    acted
}

pub(crate) fn view(world: World) -> IslandReminders {
    let outlet = lock();
    let view = outlet.view(world, now());
    ring(outlet);
    view
}

pub(crate) fn set_pause(pause: Option<NoticePause>) -> bool {
    let mut outlet = lock();
    if outlet.pause == pause {
        return false;
    }
    outlet.pause = pause;
    ring(outlet);
    true
}

pub(crate) fn paused() -> bool {
    lock().paused(now())
}

pub(crate) fn refresh() {
    let outlet = lock();
    if !outlet.queue.is_idle() {
        ring(outlet);
    }
}

#[cfg(test)]
#[path = "outlet_tests.rs"]
mod tests;
