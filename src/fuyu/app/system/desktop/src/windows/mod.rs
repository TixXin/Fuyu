pub mod flash;
mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;
#[cfg(target_os = "macos")]
pub(crate) use mac::{first_other_pid, window_in_sight};

use std::{
    sync::Arc,
    time::{Duration, Instant},
};

use app_system_base::{
    Error, Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    poll::Poller,
    subscription::Subscription,
};
use fuyu_system_desktop::{
    apps::App,
    windows::{Bounds, Place, SetState, Window, WindowState},
};

pub use service::WindowsService;

const FARTHEST: i32 = 1 << 20;
const FRONT_POLL: Duration = Duration::from_millis(250);
const COVERED_POLL: Duration = Duration::from_millis(500);

pub trait Desk: Send + Sync + 'static {
    fn list(&self) -> Result<Vec<Window>>;
    fn front(&self) -> Option<Window>;
    fn follow(self: Arc<Self>) -> Box<dyn Fn() -> Option<Window> + Send> {
        Box::new(move || self.front())
    }
    fn focus(&self, id: u64) -> Result<()>;
    fn owner(&self, id: u64) -> Option<u32>;
    fn place(&self, id: u64, bounds: Bounds) -> Result<Bounds>;
    fn set_state(&self, id: u64, state: WindowState) -> Result<()>;
    fn watch_flashes(&self, told: flash::Told) -> Result<Subscription>;
}

pub type Covering = Arc<dyn Fn() -> Vec<Bounds> + Send + Sync>;

pub struct Windows {
    desk: Arc<dyn Desk>,
    covering: Option<Covering>,
    poller: Poller,
}

type Seen = Option<(u64, String, Option<App>, bool, bool)>;

fn seen(window: Option<&Window>) -> Seen {
    window.map(|window| {
        (
            window.id,
            window.title.clone(),
            window.app.clone(),
            window.minimized,
            window.maximized,
        )
    })
}

impl Windows {
    pub fn new(desk: Arc<dyn Desk>, covering: Option<Covering>, poller: Poller) -> Self {
        Self {
            desk,
            covering,
            poller,
        }
    }

    pub fn place(&self, request: Place) -> Result<Bounds> {
        let Place { id, bounds, .. } = request;
        if !(1..=FARTHEST).contains(&bounds.width)
            || !(1..=FARTHEST).contains(&bounds.height)
            || bounds.x.saturating_abs() > FARTHEST
            || bounds.y.saturating_abs() > FARTHEST
        {
            return Err(Error::invalid("a window cannot have that size and place"));
        }
        self.another_program_has(id)?;
        self.desk.place(id, bounds)
    }

    pub fn set_state(&self, request: SetState) -> Result<()> {
        let SetState { id, state, .. } = request;
        self.another_program_has(id)?;
        self.desk.set_state(id, state)
    }

    fn another_program_has(&self, id: u64) -> Result<()> {
        let owner = self.desk.owner(id).ok_or_else(|| Error::gone("there is no such window"))?;
        if owner == std::process::id() {
            return Err(Error::protected("Fuyu handles its own windows itself"));
        }
        Ok(())
    }

    pub fn watch_front(&self, out: Out<Option<Window>>) -> Flow {
        let desk = Arc::clone(&self.desk);
        let poller = self.poller.clone();
        hold(move || {
            let mut told = None;
            let read = desk.follow();
            let mut look = move || {
                let front = read();
                let now = seen(front.as_ref());
                if told.as_ref() != Some(&now) && out.send(&front).is_ok() {
                    told = Some(now);
                }
            };
            look();
            Ok(poller.add(FRONT_POLL, move || {
                look();
                Some(FRONT_POLL)
            }))
        })
    }

    pub fn watch_flashed(&self, out: Out<Window>) -> Flow {
        let desk = Arc::clone(&self.desk);
        hold(move || {
            let gate = flash::Gate::default();
            desk.watch_flashes(Box::new(move |window| {
                if gate.lets(window.id, Instant::now()) {
                    let _ = out.send(&window);
                }
            }))
        })
    }

    fn covering(&self) -> Result<Covering> {
        self.covering
            .clone()
            .ok_or_else(|| Error::unsupported("nothing here watches for full screen"))
    }

    pub fn watch_covered(&self, out: Out<Vec<Bounds>>) -> Flow {
        let covering = self.covering();
        let poller = self.poller.clone();
        hold(move || {
            let covering = covering?;
            let latest = Latest::new(out);
            latest.publish(covering());
            Ok(poller.add(COVERED_POLL, move || {
                latest.publish(covering());
                Some(COVERED_POLL)
            }))
        })
    }
}

#[cfg(test)]
mod tests;
