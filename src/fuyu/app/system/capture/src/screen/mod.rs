#[cfg(any(windows, test))]
mod hdr;
mod rgba;
mod rule;
mod service;
mod shot;

#[cfg(windows)]
#[path = "color/win.rs"]
mod color;
#[cfg(windows)]
#[path = "controls/win.rs"]
mod controls;
#[cfg(windows)]
#[path = "gdi/win.rs"]
pub(crate) mod gdi;
#[cfg(windows)]
#[path = "shown/win.rs"]
pub(crate) mod shown;
#[cfg(windows)]
#[path = "wgc/win.rs"]
mod wgc;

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
#[path = "camera/mac.rs"]
mod camera;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Instant,
};

use app_system_base::{
    Error, Result,
    blob::Blobs,
    contract::Out,
    flow::{Flow, Latest, hold},
    reply::Calls,
    subscription::Subscription,
    trace::{Tracer, silent},
};
use fuyu_system_capture::screen::{Brightness, BrightnessState, Display, Displays, SetBrightness};

pub use rgba::Rgba;
pub use service::ScreenService;
pub(crate) use shot::{encode, overlap};
pub use shot::{Camera, MAX_PIXELS, MAX_SIDE, Picture};

pub type Reader = Box<dyn FnMut() -> Result<Brightness>>;
pub type Changed = Box<dyn Fn() + Send + Sync>;

pub trait Monitors: Send + Sync {
    fn displays(&self) -> Result<Vec<Display>>;
    fn open_reader(&self) -> Reader;
    fn open_reader_with(&self, writes: Arc<AtomicU64>) -> Reader {
        let _ = writes;
        self.open_reader()
    }
    fn set_brightness(&self, level: f32) -> Result<()>;
    fn watch_displays(&self, changed: Changed) -> Result<Subscription>;
}

pub struct Screens {
    monitors: Arc<dyn Monitors>,
    camera: Arc<dyn Camera>,
    setting: Mutex<()>,
    brightness_writes: Arc<AtomicU64>,
    blobs: Option<Blobs>,
    trace: Tracer,
    calls: Calls,
}

impl Screens {
    pub fn new(monitors: Arc<dyn Monitors>, camera: Arc<dyn Camera>) -> Self {
        Self {
            monitors,
            camera,
            setting: Mutex::new(()),
            brightness_writes: Arc::new(AtomicU64::new(0)),
            blobs: None,
            trace: silent(),
            calls: Calls::new(4),
        }
    }

    pub fn release(&self, owner: &str) {
        self.calls.release(owner);
    }

    pub fn keeping(mut self, blobs: Blobs) -> Self {
        self.blobs = Some(blobs);
        self
    }

    pub fn traced(mut self, trace: Tracer) -> Self {
        self.trace = trace;
        self
    }

    pub fn displays(&self) -> Result<Displays> {
        let displays = self.monitors.displays()?;
        Ok(Displays::new(displays))
    }

    pub fn brightness(&self) -> Result<Brightness> {
        (self.monitors.open_reader())()
    }

    pub fn set_brightness(&self, request: SetBrightness) -> Result<()> {
        if !request.level.is_finite() {
            return Err(Error::invalid("the brightness is not a number"));
        }
        let _one_at_a_time = self.setting.lock().unwrap_or_else(PoisonError::into_inner);
        struct Writing<'a>(&'a AtomicU64);
        impl Drop for Writing<'_> {
            fn drop(&mut self) {
                self.0.fetch_add(1, Ordering::AcqRel);
            }
        }
        self.brightness_writes.fetch_add(1, Ordering::AcqRel);
        let _writing = Writing(&self.brightness_writes);
        self.monitors.set_brightness(request.level.clamp(0.0, 1.0))
    }

    pub fn watch_displays(&self, out: Out<Displays>) -> Flow {
        let monitors = Arc::clone(&self.monitors);
        hold(move || {
            let latest = Latest::new(out);
            let heard = Arc::clone(&latest);
            let reader = Arc::clone(&monitors);
            let watch = monitors.watch_displays(Box::new(move || {
                heard.publish_with(|| read_displays(reader.as_ref()));
            }))?;
            latest.publish_with(|| read_displays(monitors.as_ref()));
            Ok(watch)
        })
    }

    pub fn watch_brightness(&self, out: Out<BrightnessState>) -> Flow {
        let monitors = Arc::clone(&self.monitors);
        let writes = Arc::clone(&self.brightness_writes);
        hold(move || {
            let (stop, stopped) = mpsc::channel::<()>();
            let latest = Latest::new(out);
            thread::Builder::new()
                .name("fuyu-brightness".into())
                .spawn(move || follow(monitors.as_ref(), &writes, &stopped, &latest))
                .map_err(|error| Error::failed(error.to_string()))?;
            Ok(Subscription::new(move || drop(stop)))
        })
    }
}

fn read_displays(monitors: &dyn Monitors) -> Option<Displays> {
    let displays = monitors.displays().ok()?;
    Some(Displays::new(displays))
}

fn follow(
    monitors: &dyn Monitors,
    writes: &Arc<AtomicU64>,
    stopped: &Receiver<()>,
    latest: &Latest<BrightnessState>,
) {
    let mut reader = monitors.open_reader_with(Arc::clone(writes));
    let mut last = None;
    let mut unchanged_since = Instant::now();
    loop {
        let reading = reader().map(shown);
        let state = match &reading {
            Ok(now) => BrightnessState::new(Some(*now)).with_problem(None),
            Err(error) => BrightnessState::new(None).with_problem(Some(error.message.clone())),
        };
        latest.publish(state);
        let level = reading.as_ref().ok().map(|now| now.level);
        if std::mem::replace(&mut last, level) != level {
            unchanged_since = Instant::now();
        }
        let wait = rule::next_read(reading.is_ok(), unchanged_since.elapsed());
        if stopped.recv_timeout(wait) != Err(RecvTimeoutError::Timeout) {
            break;
        }
        if reading.is_err() {
            reader = monitors.open_reader_with(Arc::clone(writes));
        }
    }
}

fn shown(brightness: Brightness) -> Brightness {
    let level = (brightness.level.clamp(0.0, 1.0) * 100.0).round() / 100.0;
    brightness.with_level(level)
}

#[cfg(test)]
mod tests;
