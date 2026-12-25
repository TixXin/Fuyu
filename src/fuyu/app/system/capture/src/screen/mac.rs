use std::{
    ffi::{CStr, c_char, c_void},
    sync::{Mutex, OnceLock, PoisonError, mpsc},
    time::Duration,
};

use app_system_base::{Error, Result, poll::Poller, subscription::Subscription};
use fuyu_system_capture::screen::{Brightness, Display, Rect};

use super::{Changed, Monitors, Reader, overlap};

const MAX_DISPLAYS: usize = 32;
const DISPLAYS_POLL: Duration = Duration::from_secs(2);
const MAIN_WAIT: Duration = Duration::from_millis(250);
const LIBRARY: &CStr =
    c"/System/Library/PrivateFrameworks/DisplayServices.framework/DisplayServices";

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CGRect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

type Id = *mut c_void;

static LAST_TOLD: Mutex<Vec<Display>> = Mutex::new(Vec::new());

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGGetActiveDisplayList(max: u32, ids: *mut u32, count: *mut u32) -> i32;
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsBuiltin(display: u32) -> u32;
    fn CGDisplayBounds(display: u32) -> CGRect;
    fn CGDisplayCopyDisplayMode(display: u32) -> *const c_void;
    fn CGDisplayModeGetPixelWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeGetWidth(mode: *const c_void) -> usize;
    fn CGDisplayModeRelease(mode: *const c_void);
}

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    static NSApp: *const c_void;
}

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    #[cfg(target_arch = "x86_64")]
    fn objc_msgSend_stret();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
}

unsafe extern "C" {
    static _dispatch_main_q: c_void;
    fn dispatch_async_f(
        queue: *const c_void,
        context: *mut c_void,
        work: unsafe extern "C" fn(*mut c_void),
    );
}

type Get = unsafe extern "C" fn(u32, *mut f32) -> i32;
type Set = unsafe extern "C" fn(u32, f32) -> i32;
type CanChange = unsafe extern "C" fn(u32) -> u8;

#[derive(Clone, Copy)]
struct ScreenFacts {
    id: u32,
    visible: CGRect,
    backing: f64,
}

struct NsScreens {
    main_height: Option<f64>,
    screens: Vec<ScreenFacts>,
}

fn sel(name: &CStr) -> Id {
    unsafe { sel_registerName(name.as_ptr()) }
}

unsafe fn msg_send_fn<F: Copy>() -> F {
    const { assert!(size_of::<F>() == size_of::<unsafe extern "C" fn()>()) };
    let ptr = objc_msgSend as unsafe extern "C" fn();
    unsafe { std::mem::transmute_copy::<unsafe extern "C" fn(), F>(&ptr) }
}

#[cfg(target_arch = "x86_64")]
unsafe fn msg_send_stret_fn<F: Copy>() -> F {
    const { assert!(size_of::<F>() == size_of::<unsafe extern "C" fn()>()) };
    let ptr = objc_msgSend_stret as unsafe extern "C" fn();
    unsafe { std::mem::transmute_copy::<unsafe extern "C" fn(), F>(&ptr) }
}

fn send_id(target: Id, name: &CStr) -> Id {
    if target.is_null() {
        return std::ptr::null_mut();
    }
    let call: unsafe extern "C" fn(Id, Id) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn send_arg(target: Id, name: &CStr, arg: Id) -> Id {
    if target.is_null() || arg.is_null() {
        return std::ptr::null_mut();
    }
    let call: unsafe extern "C" fn(Id, Id, Id) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), arg) }
}

fn send_cstr(target: Id, name: &CStr, text: *const c_char) -> Id {
    if target.is_null() {
        return std::ptr::null_mut();
    }
    let call: unsafe extern "C" fn(Id, Id, *const c_char) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), text) }
}

fn send_at(target: Id, name: &CStr, index: usize) -> Id {
    if target.is_null() {
        return std::ptr::null_mut();
    }
    let call: unsafe extern "C" fn(Id, Id, usize) -> Id = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name), index) }
}

fn send_usize(target: Id, name: &CStr) -> usize {
    if target.is_null() {
        return 0;
    }
    let call: unsafe extern "C" fn(Id, Id) -> usize = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn send_u32(target: Id, name: &CStr) -> u32 {
    if target.is_null() {
        return 0;
    }
    let call: unsafe extern "C" fn(Id, Id) -> u32 = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

fn send_f64(target: Id, name: &CStr) -> f64 {
    if target.is_null() {
        return 0.0;
    }
    let call: unsafe extern "C" fn(Id, Id) -> f64 = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

#[cfg(target_arch = "aarch64")]
fn send_rect(target: Id, name: &CStr) -> CGRect {
    if target.is_null() {
        return CGRect::default();
    }
    let call: unsafe extern "C" fn(Id, Id) -> CGRect = unsafe { msg_send_fn() };
    unsafe { call(target, sel(name)) }
}

#[cfg(target_arch = "x86_64")]
fn send_rect(target: Id, name: &CStr) -> CGRect {
    if target.is_null() {
        return CGRect::default();
    }
    let mut out = CGRect::default();
    let call: unsafe extern "C" fn(*mut CGRect, Id, Id) = unsafe { msg_send_stret_fn() };
    unsafe { call(&raw mut out, target, sel(name)) };
    out
}

fn read_ns_screens_on_main() -> NsScreens {
    let pool = unsafe { objc_autoreleasePoolPush() };
    let class = unsafe { objc_getClass(c"NSScreen".as_ptr()) };
    let screens = send_id(class, c"screens");
    let count = send_usize(screens, c"count");
    let main_height = if count > 0 {
        let first = send_at(screens, c"objectAtIndex:", 0);
        let height = send_rect(first, c"frame").height;
        (height.is_finite() && height > 0.0).then_some(height)
    } else {
        None
    };
    let str_class = unsafe { objc_getClass(c"NSString".as_ptr()) };
    let key = send_cstr(str_class, c"stringWithUTF8String:", c"NSScreenNumber".as_ptr());
    let mut found = Vec::with_capacity(count);
    for index in 0..count {
        let screen = send_at(screens, c"objectAtIndex:", index);
        let desc = send_id(screen, c"deviceDescription");
        let number = send_arg(desc, c"objectForKey:", key);
        if number.is_null() {
            continue;
        }
        let id = send_u32(number, c"unsignedIntValue");
        if id == 0 {
            continue;
        }
        found.push(ScreenFacts {
            id,
            visible: send_rect(screen, c"visibleFrame"),
            backing: send_f64(screen, c"backingScaleFactor"),
        });
    }
    unsafe { objc_autoreleasePoolPop(pool) };
    NsScreens {
        main_height,
        screens: found,
    }
}

unsafe extern "C" fn run_read_on_main(context: *mut c_void) {
    let sender = unsafe { Box::from_raw(context.cast::<mpsc::SyncSender<NsScreens>>()) };
    let _ = sender.send(read_ns_screens_on_main());
}

fn ns_screens() -> Option<NsScreens> {
    if unsafe { libc::pthread_main_np() } != 0 {
        return Some(read_ns_screens_on_main());
    }
    if unsafe { NSApp }.is_null() {
        return Some(NsScreens {
            main_height: None,
            screens: Vec::new(),
        });
    }
    let (sender, receiver) = mpsc::sync_channel(1);
    let context = Box::into_raw(Box::new(sender)).cast::<c_void>();
    unsafe { dispatch_async_f(&raw const _dispatch_main_q, context, run_read_on_main) };
    receiver.recv_timeout(MAIN_WAIT).ok()
}

pub(crate) fn rect_from_cg(area: CGRect) -> Rect {
    if !area.x.is_finite()
        || !area.y.is_finite()
        || !area.width.is_finite()
        || !area.height.is_finite()
    {
        return Rect {
            x: 0,
            y: 0,
            width: 0,
            height: 0,
        };
    }
    let x = area.x.round() as i32;
    let y = area.y.round() as i32;
    if area.width <= 0.0 || area.height <= 0.0 {
        return Rect {
            x,
            y,
            width: 0,
            height: 0,
        };
    }
    let right = (area.x + area.width).round() as i32;
    let bottom = (area.y + area.height).round() as i32;
    Rect {
        x,
        y,
        width: right.saturating_sub(x).max(0),
        height: bottom.saturating_sub(y).max(0),
    }
}

pub(crate) fn scale_from_mode(
    pixel_width: usize,
    mode_width: usize,
    bounds_width: f64,
    backing: Option<f64>,
) -> f32 {
    let raw = if pixel_width > 0 && mode_width > 0 {
        pixel_width as f64 / mode_width as f64
    } else if let Some(backing) = backing.filter(|&value| value.is_finite() && value > 0.0) {
        backing
    } else if pixel_width > 0 && bounds_width > 0.0 {
        pixel_width as f64 / bounds_width
    } else {
        1.0
    };
    if raw.is_finite() && raw > 0.0 {
        raw as f32
    } else {
        1.0
    }
}

pub(crate) fn visible_to_cg(visible: CGRect, main_height: f64, bounds: Rect) -> Rect {
    if !visible.x.is_finite()
        || !visible.y.is_finite()
        || !visible.width.is_finite()
        || !visible.height.is_finite()
        || !main_height.is_finite()
        || visible.width <= 0.0
        || visible.height <= 0.0
        || main_height <= 0.0
    {
        return bounds;
    }
    let converted = rect_from_cg(CGRect {
        x: visible.x,
        y: main_height - (visible.y + visible.height),
        width: visible.width,
        height: visible.height,
    });
    overlap(converted, bounds).unwrap_or(bounds)
}

fn active() -> Vec<u32> {
    let mut ids = [0u32; MAX_DISPLAYS];
    let mut count = 0u32;
    let status =
        unsafe { CGGetActiveDisplayList(MAX_DISPLAYS as u32, ids.as_mut_ptr(), &mut count) };
    if status != 0 {
        return Vec::new();
    }
    ids.into_iter().take((count as usize).min(MAX_DISPLAYS)).collect()
}

fn display_scale(display: u32, bounds_width: f64, backing: Option<f64>) -> f32 {
    let mode = unsafe { CGDisplayCopyDisplayMode(display) };
    if mode.is_null() {
        return scale_from_mode(0, 0, bounds_width, backing);
    }
    let (pixels, points) = unsafe {
        let pixels = CGDisplayModeGetPixelWidth(mode);
        let points = CGDisplayModeGetWidth(mode);
        CGDisplayModeRelease(mode);
        (pixels, points)
    };
    scale_from_mode(pixels, points, bounds_width, backing)
}

fn collect_displays(facts: Option<&NsScreens>) -> Vec<Display> {
    let ids = active();
    if ids.is_empty() {
        return Vec::new();
    }
    let main_id = unsafe { CGMainDisplayID() };
    let main_height = facts
        .and_then(|ns| ns.main_height)
        .unwrap_or_else(|| unsafe { CGDisplayBounds(main_id) }.height);
    let screens = facts.map_or(&[][..], |ns| ns.screens.as_slice());
    ids.into_iter()
        .filter_map(|display| {
            let cg = unsafe { CGDisplayBounds(display) };
            let bounds = rect_from_cg(cg);
            if bounds.width <= 0 || bounds.height <= 0 {
                return None;
            }
            let screen = screens.iter().find(|entry| entry.id == display);
            let work_area =
                screen.map_or(bounds, |entry| visible_to_cg(entry.visible, main_height, bounds));
            let scale = display_scale(display, cg.width, screen.map(|entry| entry.backing));
            Some(Display {
                id: display.to_string(),
                bounds,
                work_area,
                scale,
                primary: display == main_id,
            })
        })
        .collect()
}

fn settle(mut found: Vec<Display>, told: bool, last: &Mutex<Vec<Display>>) -> Vec<Display> {
    let mut last = last.lock().unwrap_or_else(PoisonError::into_inner);
    if told {
        last.clone_from(&found);
        return found;
    }
    for display in &mut found {
        let same = |old: &&Display| old.id == display.id && old.bounds == display.bounds;
        if let Some(old) = last.iter().find(same) {
            display.work_area = old.work_area;
        }
    }
    found
}

pub fn displays() -> Vec<Display> {
    let facts = ns_screens();
    settle(collect_displays(facts.as_ref()), facts.is_some(), &LAST_TOLD)
}

pub(crate) fn display_geometries() -> Vec<Display> {
    collect_displays(None)
}

#[derive(Clone, Copy)]
struct Symbols {
    get: Get,
    set: Option<Set>,
    can_change: Option<CanChange>,
    changed: Option<Set>,
}

fn symbol(library: *mut c_void, name: &CStr) -> Option<*mut c_void> {
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!found.is_null()).then_some(found)
}

fn load_symbols() -> Option<Symbols> {
    static SYMBOLS: OnceLock<Option<Symbols>> = OnceLock::new();
    *SYMBOLS.get_or_init(|| {
        let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if library.is_null() {
            return None;
        }
        let Some(get) = symbol(library, c"DisplayServicesGetBrightness") else {
            unsafe { libc::dlclose(library) };
            return None;
        };
        Some(Symbols {
            get: unsafe { std::mem::transmute::<*mut c_void, Get>(get) },
            set: symbol(library, c"DisplayServicesSetBrightness")
                .map(|found| unsafe { std::mem::transmute::<*mut c_void, Set>(found) }),
            can_change: symbol(library, c"DisplayServicesCanChangeBrightness")
                .map(|found| unsafe { std::mem::transmute::<*mut c_void, CanChange>(found) }),
            changed: symbol(library, c"DisplayServicesBrightnessChanged")
                .map(|found| unsafe { std::mem::transmute::<*mut c_void, Set>(found) }),
        })
    })
}

fn builtin_display() -> Option<u32> {
    active()
        .into_iter()
        .find(|&display| unsafe { CGDisplayIsBuiltin(display) } != 0)
}

impl Symbols {
    fn can_set(&self, display: u32) -> bool {
        self.set.is_some()
            && self
                .can_change
                .is_none_or(|can_change| unsafe { can_change(display) != 0 })
    }

    fn read(&self, display: u32) -> Result<Brightness> {
        let mut level = 0.0f32;
        let status = unsafe { (self.get)(display, &mut level) };
        if status != 0 || !level.is_finite() {
            return Err(Error::unsupported(
                "the display did not tell its brightness",
            ));
        }
        Ok(Brightness {
            level: level.clamp(0.0, 1.0),
            settable: self.can_set(display),
        })
    }

    fn write(&self, display: u32, level: f32) -> Result<()> {
        if !level.is_finite() {
            return Err(Error::invalid("the brightness is not a number"));
        }
        let refused = || Error::unsupported("this display does not accept a brightness change");
        if !self.can_set(display) {
            return Err(refused());
        }
        let set = self.set.ok_or_else(refused)?;
        let clamped = level.clamp(0.0, 1.0);
        let status = unsafe { set(display, clamped) };
        if status != 0 {
            return Err(refused());
        }
        if let Some(changed) = self.changed {
            let _ = unsafe { changed(display, clamped) };
        }
        Ok(())
    }
}

fn unsupported_panel() -> Error {
    Error::unsupported("only a built-in display's brightness is supported")
}

pub struct System {
    pub poller: Poller,
}

impl Monitors for System {
    fn displays(&self) -> Result<Vec<Display>> {
        Ok(displays())
    }

    fn open_reader(&self) -> Reader {
        let symbols = load_symbols();
        Box::new(move || {
            let display = builtin_display().ok_or_else(unsupported_panel)?;
            let symbols = symbols.as_ref().ok_or_else(unsupported_panel)?;
            symbols.read(display)
        })
    }

    fn set_brightness(&self, level: f32) -> Result<()> {
        let display = builtin_display().ok_or_else(unsupported_panel)?;
        let symbols = load_symbols().ok_or_else(unsupported_panel)?;
        symbols.write(display, level)
    }

    fn watch_displays(&self, changed: Changed) -> Result<Subscription> {
        let mut last = displays();
        Ok(self.poller.add(DISPLAYS_POLL, move || {
            let Some(facts) = ns_screens() else {
                return Some(DISPLAYS_POLL);
            };
            let now = settle(collect_displays(Some(&facts)), true, &LAST_TOLD);
            if now != last {
                last = now;
                changed();
            }
            Some(DISPLAYS_POLL)
        }))
    }
}

#[cfg(test)]
mod tests;
