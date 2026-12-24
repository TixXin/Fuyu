mod rule;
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
    sync::Arc,
    time::{Duration, Instant},
};

use app_system_base::{
    Result, events::Events, fanout::Fanout, poll::Poller, subscription::Subscription,
};
use fuyu_system_machine::device::{InUse, LockState, SERVICE};
use serde_json::Value;

pub use service::DeviceService;

const LOCK_POLL: Duration = Duration::from_millis(150);

pub type Report = Box<dyn FnMut(InUse) + Send>;

pub trait Sensors: Send + Sync {
    fn in_use(&self) -> Result<InUse>;
    fn caps_lock(&self) -> bool;
    fn num_lock(&self) -> bool;
    fn watch_in_use(&self, report: Report) -> Result<Subscription>;
}

#[derive(Clone, Copy)]
enum Key {
    Caps,
    Num,
}

impl Key {
    fn state(self) -> &'static str {
        match self {
            Self::Caps => "caps_lock",
            Self::Num => "num_lock",
        }
    }

    fn read(self, sensors: &dyn Sensors) -> bool {
        match self {
            Self::Caps => sensors.caps_lock(),
            Self::Num => sensors.num_lock(),
        }
    }
}

pub struct Devices {
    sensors: Arc<dyn Sensors>,
    poller: Poller,
    in_use: Fanout,
    caps: Fanout,
    num: Fanout,
}

impl Devices {
    pub fn new(sensors: Arc<dyn Sensors>, events: Arc<dyn Events>, poller: Poller) -> Self {
        Self {
            sensors,
            poller,
            in_use: Fanout::new(SERVICE, Arc::clone(&events)),
            caps: Fanout::new(SERVICE, Arc::clone(&events)),
            num: Fanout::new(SERVICE, events),
        }
    }

    pub fn in_use(&self) -> Result<InUse> {
        self.sensors.in_use()
    }

    pub fn caps_lock(&self) -> LockState {
        unchanged(self.sensors.caps_lock())
    }

    pub fn num_lock(&self) -> LockState {
        unchanged(self.sensors.num_lock())
    }

    pub fn watch_in_use(&self, owner: &str) -> Result<Subscription> {
        const STATE: &str = "in_use";
        let sensors = Arc::clone(&self.sensors);
        self.in_use.subscribe_state(
            owner,
            STATE,
            || self.sensors.in_use().ok().and_then(json),
            move |outlet| {
                sensors.watch_in_use(Box::new(move |now| {
                    if let Some(body) = json(now) {
                        outlet.publish(STATE, body);
                    }
                }))
            },
        )
    }

    pub fn watch_caps_lock(&self, owner: &str) -> Result<Subscription> {
        self.watch_key(&self.caps, Key::Caps, owner)
    }

    pub fn watch_num_lock(&self, owner: &str) -> Result<Subscription> {
        self.watch_key(&self.num, Key::Num, owner)
    }

    fn watch_key(&self, fanout: &Fanout, key: Key, owner: &str) -> Result<Subscription> {
        let sensors = Arc::clone(&self.sensors);
        let poller = self.poller.clone();
        let current = || json(unchanged(key.read(&*self.sensors)));
        fanout.subscribe_state(owner, key.state(), current, move |outlet| {
            let mut toggle = rule::Toggle::default();
            toggle.update(key.read(&*sensors), Duration::ZERO);
            let mut last = Instant::now();
            Ok(poller.add(LOCK_POLL, move || {
                let now = Instant::now();
                let gap = now.duration_since(std::mem::replace(&mut last, now));
                if let Some((on, cause)) = toggle.update(key.read(&*sensors), gap)
                    && let Some(body) = json(LockState {
                        on,
                        cause: Some(cause),
                    })
                {
                    outlet.publish(key.state(), body);
                }
                Some(LOCK_POLL)
            }))
        })
    }
}

fn unchanged(on: bool) -> LockState {
    LockState { on, cause: None }
}

fn json(value: impl serde::Serialize) -> Option<Value> {
    serde_json::to_value(value).ok()
}

#[cfg(test)]
mod tests;
