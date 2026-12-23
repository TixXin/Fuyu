use std::{
    collections::BTreeSet,
    sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock, PoisonError},
    time::Duration,
};

use serde::{Deserialize, Serialize};

use crate::{
    locale::Locale,
    notice_pause::NoticePause,
    reminders::{Reminder, ReminderAction, ReminderQueue, ReminderSink, ToastChange},
};

const LONGEST_WAIT_MS: i64 = 60_000;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct World {
    pub island_open: bool,
    pub covered: bool,
    pub quiet: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct IslandReminders {
    pub reminders: Vec<Reminder>,
    pub held: bool,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Step {
    pub publish: Option<IslandReminders>,
    pub toasts: Vec<ToastChange>,
    pub wait: Option<Duration>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passing {
    Island,
    Held,
    Toast,
}

pub trait Desk: Send + 'static {
    fn world(&self) -> World;
    fn locale(&self) -> Locale {
        Locale::Chinese
    }
    fn publish(&self, view: &IslandReminders);
    fn show_toast(&self, reminder: &Reminder);
    fn close_toast(&self, id: &str);
}

#[derive(Debug, Default)]
pub struct Outlet {
    queue: ReminderQueue,
    pause: Option<NoticePause>,
    published: Option<IslandReminders>,
    drawn_here: BTreeSet<String>,
    rung: bool,
}

impl Outlet {
    pub const fn new() -> Self {
        Self { queue: ReminderQueue::new(), pause: None, published: None, drawn_here: BTreeSet::new(), rung: false }
    }

    pub fn paused(&self, now: i64) -> bool {
        self.pause.as_ref().is_some_and(|pause| pause.active(now))
    }

    pub fn passing(&self, world: World, now: i64) -> Passing {
        if world.island_open {
            Passing::Island
        } else if world.quiet || self.paused(now) {
            Passing::Held
        } else {
            Passing::Toast
        }
    }

    pub fn view(&self, world: World, now: i64) -> IslandReminders {
        let reminders: Vec<Reminder> = self.queue.shown().iter().filter(|reminder| !reminder.drawn_by_island() || self.drawn_here.contains(&reminder.id)).cloned().collect();
        IslandReminders { held: !reminders.is_empty() && (world.covered || self.paused(now)), reminders }
    }

    pub fn step(&mut self, world: World, now: i64) -> Step {
        self.step_in(world, now, Locale::Chinese)
    }

    pub fn step_in(&mut self, world: World, now: i64, locale: Locale) -> Step {
        self.queue.bring_back(now);
        let (publish, toasts) = if world.island_open {
            let view = self.view(world, now);
            let publish = (self.published.as_ref() != Some(&view)).then(|| view.clone());
            self.published = Some(view);
            (publish, self.queue.take_back_toasts())
        } else {
            self.published = None;
            let held = world.quiet || self.paused(now);
            (None, self.queue.toasts_in(held, locale))
        };
        let pause_ends = self.pause.as_ref().and_then(NoticePause::ends_at).filter(|at| *at > now && !self.queue.shown().is_empty());
        let wait = self.queue.next_snooze().into_iter().chain(pause_ends).min().map(|at| Duration::from_millis((at - now).clamp(0, LONGEST_WAIT_MS).unsigned_abs()));
        Step { publish, toasts, wait }
    }
}

#[derive(Default)]
pub struct OutletRunner {
    outlet: Mutex<Outlet>,
    bell: Condvar,
}

fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

impl OutletRunner {
    pub const fn new() -> Self {
        Self { outlet: Mutex::new(Outlet::new()), bell: Condvar::new() }
    }

    fn lock(&self) -> MutexGuard<'_, Outlet> {
        self.outlet.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn ring(&self, mut outlet: MutexGuard<'_, Outlet>) {
        outlet.rung = true;
        drop(outlet);
        self.bell.notify_one();
    }

    pub fn start(self: &Arc<Self>, pause: Option<NoticePause>, desk: impl Desk) {
        self.lock().pause = pause;
        let runner = Arc::clone(self);
        let spawned = std::thread::Builder::new().name("fuyu-reminders".into()).spawn(move || runner.run(&desk));
        if let Err(error) = spawned {
            eprintln!("reminders will not be shown: {error}");
        }
    }

    fn run(&self, desk: &impl Desk) {
        loop {
            self.lock().rung = false;
            let world = desk.world();
            let locale = desk.locale();
            let step = self.lock().step_in(world, now(), locale);
            if let Some(view) = &step.publish {
                desk.publish(view);
            }
            for change in &step.toasts {
                match change {
                    ToastChange::Show(reminder) => desk.show_toast(reminder),
                    ToastChange::Close(id) => desk.close_toast(id),
                }
            }
            let outlet = self.lock();
            match step.wait {
                Some(wait) => drop(self.bell.wait_timeout_while(outlet, wait, |outlet| !outlet.rung).unwrap_or_else(PoisonError::into_inner)),
                None => drop(self.bell.wait_while(outlet, |outlet| !outlet.rung).unwrap_or_else(PoisonError::into_inner)),
            }
        }
    }

    pub fn push(&self, reminder: Reminder) {
        let mut outlet = self.lock();
        outlet.queue.push(reminder);
        self.ring(outlet);
    }

    pub fn replace_source(&self, source: &str, reminders: Vec<Reminder>) {
        let mut outlet = self.lock();
        outlet.queue.replace_source(source, reminders);
        self.ring(outlet);
    }

    pub fn draw_here(&self, ids: &BTreeSet<String>) {
        let mut outlet = self.lock();
        if outlet.drawn_here != *ids {
            outlet.drawn_here.clone_from(ids);
            self.ring(outlet);
        }
    }

    pub fn withdraw(&self, settled: &dyn Fn(&Reminder) -> bool) {
        let mut outlet = self.lock();
        if outlet.queue.withdraw(settled) {
            self.ring(outlet);
        }
    }

    pub fn act(&self, id: &str, action: ReminderAction) -> bool {
        let mut outlet = self.lock();
        let acted = outlet.queue.act(id, action, now());
        if acted {
            self.ring(outlet);
        }
        acted
    }

    pub fn forget_toast(&self, id: &str) -> bool {
        self.lock().queue.forget_toast(id)
    }

    pub fn view(&self, world: World) -> IslandReminders {
        let outlet = self.lock();
        let view = outlet.view(world, now());
        self.ring(outlet);
        view
    }

    pub fn set_pause(&self, pause: Option<NoticePause>) -> bool {
        let mut outlet = self.lock();
        if outlet.pause == pause {
            return false;
        }
        outlet.pause = pause;
        self.ring(outlet);
        true
    }

    pub fn paused(&self) -> bool {
        self.lock().paused(now())
    }

    pub fn passing(&self, world: World) -> Passing {
        self.lock().passing(world, now())
    }

    pub fn refresh(&self) {
        let outlet = self.lock();
        if !outlet.queue.is_idle() {
            self.ring(outlet);
        }
    }
}

impl ReminderSink for OutletRunner {
    fn push(&self, reminder: Reminder) {
        OutletRunner::push(self, reminder);
    }

    fn replace_source(&self, source: &str, reminders: Vec<Reminder>) {
        OutletRunner::replace_source(self, source, reminders);
    }

    fn withdraw(&self, settled: &dyn Fn(&Reminder) -> bool) {
        OutletRunner::withdraw(self, settled);
    }

    fn paused(&self) -> bool {
        OutletRunner::paused(self)
    }

    fn draw_here(&self, ids: &BTreeSet<String>) {
        OutletRunner::draw_here(self, ids);
    }
}

pub fn global() -> &'static Arc<OutletRunner> {
    static GLOBAL: OnceLock<Arc<OutletRunner>> = OnceLock::new();
    GLOBAL.get_or_init(|| Arc::new(OutletRunner::new()))
}

pub fn start(pause: Option<NoticePause>, desk: impl Desk) {
    global().start(pause, desk);
}

pub fn push(reminder: Reminder) {
    global().push(reminder);
}

pub fn replace_source(source: &str, reminders: Vec<Reminder>) {
    global().replace_source(source, reminders);
}

pub fn act(id: &str, action: ReminderAction) -> bool {
    global().act(id, action)
}

pub fn forget_toast(id: &str) -> bool {
    global().forget_toast(id)
}

pub fn view(world: World) -> IslandReminders {
    global().view(world)
}

pub fn set_pause(pause: Option<NoticePause>) -> bool {
    global().set_pause(pause)
}

pub fn paused() -> bool {
    global().paused()
}

pub fn passing(world: World) -> Passing {
    global().passing(world)
}

pub fn refresh() {
    global().refresh();
}

#[cfg(test)]
#[path = "outlet_tests.rs"]
mod tests;
