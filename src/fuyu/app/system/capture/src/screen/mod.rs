mod rule;
mod service;

#[cfg(windows)]
#[path = "brightness/win.rs"]
mod brightness;
#[cfg(windows)]
#[path = "monitors/win.rs"]
mod monitors;
#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Instant,
};

use app_system_base::{
    Error, Result,
    events::Events,
    fanout::{Fanout, Outlet},
    subscription::Subscription,
};
use fuyu_system_capture::screen::{
    Brightness, BrightnessState, Display, Displays, SERVICE, SetBrightness,
};
use serde_json::Value;

pub use service::ScreenService;

const DISPLAYS: &str = "displays";
const BRIGHTNESS: &str = "brightness";

pub type Reader = Box<dyn FnMut() -> Result<Brightness>>;
pub type Changed = Box<dyn Fn() + Send + Sync>;

pub trait Monitors: Send + Sync {
    fn displays(&self) -> Result<Vec<Display>>;
    fn open_reader(&self) -> Reader;
    fn set_brightness(&self, level: f32) -> Result<()>;
    fn watch_displays(&self, changed: Changed) -> Result<Subscription>;
}

pub struct Screens {
    monitors: Arc<dyn Monitors>,
    displays: Fanout,
    brightness: Fanout,
    setting: Mutex<()>,
}

impl Screens {
    pub fn new(monitors: Arc<dyn Monitors>, events: Arc<dyn Events>) -> Self {
        Self {
            monitors,
            displays: Fanout::new(SERVICE, Arc::clone(&events)),
            brightness: Fanout::new(SERVICE, events),
            setting: Mutex::new(()),
        }
    }

    pub fn displays(&self) -> Result<Displays> {
        let displays = self.monitors.displays()?;
        Ok(Displays { displays })
    }

    pub fn brightness(&self) -> Result<Brightness> {
        (self.monitors.open_reader())()
    }

    pub fn set_brightness(&self, request: SetBrightness) -> Result<()> {
        if !request.level.is_finite() {
            return Err(Error::invalid("the brightness is not a number"));
        }
        let _one_at_a_time = self.setting.lock().unwrap_or_else(PoisonError::into_inner);
        self.monitors.set_brightness(request.level.clamp(0.0, 1.0))
    }

    pub fn watch_displays(&self, owner: &str) -> Result<Subscription> {
        let monitors = Arc::clone(&self.monitors);
        let current = || self.displays().ok().and_then(json);
        self.displays
            .subscribe_state(owner, DISPLAYS, current, move |outlet| {
                let reader = Arc::clone(&monitors);
                monitors.watch_displays(Box::new(move || {
                    let body = reader
                        .displays()
                        .ok()
                        .and_then(|displays| json(Displays { displays }));
                    if let Some(body) = body {
                        outlet.publish(DISPLAYS, body);
                    }
                }))
            })
    }

    pub fn watch_brightness(&self, owner: &str) -> Result<Subscription> {
        let monitors = Arc::clone(&self.monitors);
        self.brightness.subscribe_state(
            owner,
            BRIGHTNESS,
            || None,
            move |outlet| {
                let (stop, stopped) = mpsc::channel::<()>();
                let thread = thread::Builder::new()
                    .name("fuyu-brightness".into())
                    .spawn(move || follow(monitors.as_ref(), &stopped, &outlet))
                    .map_err(|error| Error::failed(error.to_string()))?;
                Ok(Subscription::new(move || {
                    drop(stop);
                    if thread.thread().id() != thread::current().id() {
                        let _ = thread.join();
                    }
                }))
            },
        )
    }
}

fn follow(monitors: &dyn Monitors, stopped: &Receiver<()>, outlet: &Outlet) {
    let mut reader = monitors.open_reader();
    let mut last = None;
    let mut unchanged_since = Instant::now();
    loop {
        let reading = reader().map(shown);
        let state = match &reading {
            Ok(now) => BrightnessState {
                now: Some(*now),
                problem: None,
            },
            Err(error) => BrightnessState {
                now: None,
                problem: Some(error.message.clone()),
            },
        };
        if let Some(body) = json(state) {
            outlet.publish(BRIGHTNESS, body);
        }
        let level = reading.as_ref().ok().map(|now| now.level);
        if std::mem::replace(&mut last, level) != level {
            unchanged_since = Instant::now();
        }
        let wait = rule::next_read(reading.is_ok(), unchanged_since.elapsed());
        if stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
            break;
        }
        if reading.is_err() {
            reader = monitors.open_reader();
        }
    }
}

fn shown(brightness: Brightness) -> Brightness {
    let level = (brightness.level.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    Brightness {
        level,
        ..brightness
    }
}

fn json(value: impl serde::Serialize) -> Option<Value> {
    serde_json::to_value(value).ok()
}

#[cfg(test)]
mod tests;
