use std::{
    ffi::{CStr, c_void},
    time::Duration,
};

use app_system_base::{Error, Result, poll::Poller, subscription::Subscription};
use fuyu_system_capture::screen::{Brightness, Display, Rect};

use super::{Changed, Monitors, Reader};

const MAX_DISPLAYS: usize = 16;
const DISPLAYS_POLL: Duration = Duration::from_secs(2);
const LIBRARY: &CStr =
    c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGDisplayCopyDisplayMode(display: u32) -> *const c_void;
    fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeRelease(mode: *const c_void);
}

type Get = unsafe extern "C" fn(u32, *mut f32) -> i32;
type Set = unsafe extern "C" fn(u32, f32) -> i32;

fn active() -> Vec<u32> {
    let mut ids = [0u32; MAX_DISPLAYS];
    let mut count = 0u32;
    let status =
        unsafe { CGGetActiveDisplayList(MAX_DISPLAYS as u32, ids.as_mut_ptr(), &mut count) };
    if status != 0 {
        return Vec::new();
    }
    ids.into_iter().take(count as usize).collect()
}

fn scale(display: u32, points: f64) -> f64 {
    let mode = unsafe { CGDisplayCopyDisplayMode(display) };
    if mode.is_null() || points <= 0.0 {
        return 1.0;
    }
    let pixels = unsafe { CGDisplayModeGetPixelWidth(mode) };
    unsafe { CGDisplayModeRelease(mode) };
    pixels as f64 / points
}

fn describe(display: u32) -> Display {
    let points = unsafe { CGDisplayBounds(display) };
    let scale = scale(display, points.width);
    let pixels = |value: f64| (value * scale).round() as i32;
    let bounds = Rect {
        x: pixels(points.x),
        y: pixels(points.y),
        width: pixels(points.width),
        height: pixels(points.height),
    };
    Display {
        id: display.to_string(),
        bounds,
        work_area: bounds,
        scale: scale as f32,
        primary: display == unsafe { CGMainDisplayID() },
    }
}

pub fn displays() -> Vec<Display> {
    active().into_iter().map(describe).collect()
}

struct Builtin {
    display: u32,
    get: Get,
    set: Option<Set>,
}

fn symbol(library: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

fn builtin() -> Result<Builtin> {
    let unsupported = || Error::unsupported("only a built-in display's brightness can be read");
    let display = active()
        .into_iter()
        .find(|&display| unsafe { CGDisplayIsBuiltin(display) } != 0)
        .ok_or_else(unsupported)?;
    let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if library.is_null() {
        return Err(unsupported());
    }
    let get = symbol(library, c"DisplayServicesGetBrightness").ok_or_else(unsupported)?;
    Ok(Builtin {
        display,
        get: unsafe { std::mem::transmute::<*mut c_void, Get>(get) },
        set: symbol(library, c"DisplayServicesSetBrightness")
            .map(|found| unsafe { std::mem::transmute::<*mut c_void, Set>(found) }),
    })
}

fn read() -> Result<Brightness> {
    let builtin = builtin()?;
    let mut level = 0.0f32;
    let status = unsafe { (builtin.get)(builtin.display, &mut level) };
    if status != 0 || !level.is_finite() {
        return Err(Error::unsupported(
            "the display did not tell its brightness",
        ));
    }
    Ok(Brightness {
        level: level.clamp(0.0, 1.0),
        settable: builtin.set.is_some(),
    })
}

pub struct System {
    pub poller: Poller,
}

impl Monitors for System {
    fn displays(&self) -> Result<Vec<Display>> {
        Ok(displays())
    }

    fn open_reader(&self) -> Reader {
        Box::new(read)
    }

    fn set_brightness(&self, level: f32) -> Result<()> {
        let builtin = builtin()?;
        let refused = || Error::unsupported("this display does not accept a brightness change");
        let set = builtin.set.ok_or_else(refused)?;
        let status = unsafe { set(builtin.display, level.clamp(0.0, 1.0)) };
        (status == 0).then_some(()).ok_or_else(refused)
    }

    fn watch_displays(&self, changed: Changed) -> Result<Subscription> {
        let mut last = displays();
        Ok(self.poller.add(DISPLAYS_POLL, move || {
            let now = displays();
            if now != last {
                last = now;
                changed();
            }
            Some(DISPLAYS_POLL)
        }))
    }
}
