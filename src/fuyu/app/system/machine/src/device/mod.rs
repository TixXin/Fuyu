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
    Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    poll::Poller,
    subscription::Subscription,
};
use fuyu_system_machine::device::{InUse, LockState, SetLock};

pub use service::DeviceService;

const LOCK_POLL: Duration = Duration::from_millis(150);

pub type Report = Box<dyn FnMut(InUse) + Send>;

pub trait Sensors: Send + Sync {
    fn in_use(&self) -> Result<InUse>;
    fn caps_lock(&self) -> bool;
    fn num_lock(&self) -> bool;
    fn set_caps_lock(&self, on: bool) -> Result<()>;
    fn watch_in_use(&self, report: Report) -> Result<Subscription>;
}

type Read = fn(&dyn Sensors) -> bool;

pub struct Devices {
    sensors: Arc<dyn Sensors>,
    poller: Poller,
}

impl Devices {
    pub fn new(sensors: Arc<dyn Sensors>, poller: Poller) -> Self {
        Self { sensors, poller }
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

    pub fn set_caps_lock(&self, request: SetLock) -> Result<()> {
        self.sensors.set_caps_lock(request.on)
    }

    pub fn watch_in_use(&self, out: Out<InUse>) -> Flow {
        let sensors = Arc::clone(&self.sensors);
        hold(move || {
            let latest = Latest::new(out);
            let heard = Arc::clone(&latest);
            let watch = sensors.watch_in_use(Box::new(move |now| heard.publish(now)))?;
            latest.publish_with(|| sensors.in_use().ok());
            Ok(watch)
        })
    }

    pub fn watch_caps_lock(&self, out: Out<LockState>) -> Flow {
        self.watch_key(|sensors| sensors.caps_lock(), out)
    }

    pub fn watch_num_lock(&self, out: Out<LockState>) -> Flow {
        self.watch_key(|sensors| sensors.num_lock(), out)
    }

    fn watch_key(&self, read: Read, out: Out<LockState>) -> Flow {
        let sensors = Arc::clone(&self.sensors);
        let poller = self.poller.clone();
        hold(move || Ok(follow(sensors, &poller, read, out)))
    }
}

fn follow(
    sensors: Arc<dyn Sensors>,
    poller: &Poller,
    read: Read,
    out: Out<LockState>,
) -> Subscription {
    let mut toggle = rule::Toggle::default();
    let first = read(sensors.as_ref());
    toggle.update(first, Duration::ZERO);
    let _ = out.send(&unchanged(first));
    let mut last = Instant::now();
    poller.add(LOCK_POLL, move || {
        let now = Instant::now();
        let gap = now.duration_since(std::mem::replace(&mut last, now));
        if let Some((on, cause)) = toggle.update(read(sensors.as_ref()), gap) {
            let _ = out.send(&LockState {
                on,
                cause: Some(cause),
            });
        }
        Some(LOCK_POLL)
    })
}

fn unchanged(on: bool) -> LockState {
    LockState { on, cause: None }
}

#[cfg(test)]
mod tests;
