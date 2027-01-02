use std::{
    collections::HashMap,
    ffi::{c_int, c_void},
    process::{Command, Stdio},
    ptr::NonNull,
    sync::{Mutex, PoisonError},
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_desktop::windows::{Bounds, Window, WindowState};
use objc2::{
    msg_send,
    rc::{Retained, autoreleasepool},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};
use objc2_foundation::NSString;

mod forward;
mod place;
mod sight;
#[cfg(test)]
mod tests;

use self::{
    forward::{Reach, WindowStep, activate_window, bring_forward, lift_window, may_reopen},
    place::{Movable, put, turn},
    sight::{Found, Known, in_order, in_sight, out_of_sight},
};
use super::{Desk, flash::Told};
use crate::apps::{front_process, program};

const ON_SCREEN_ONLY: u32 = 1;
const WITHOUT_THE_DESKTOP: u32 = 1 << 4;
const ALL_ITS_WINDOWS: usize = 1;
const WITH_A_DOCK_ICON: isize = 0;
const ANSWER_SECONDS: f32 = 0.3;
const MOVE_SECONDS: f32 = 0.6;
const POINT: u32 = 1;
const SIZE: u32 = 2;
const FOR_SCREEN_READERS: &str = "AXEnhancedUserInterface";

type Facts = CFDictionary<CFString, CFType>;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, beside: u32) -> Option<NonNull<CFArray<Facts>>>;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFGetTypeID(cf: *const CFType) -> usize;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementGetTypeID() -> usize;
    fn AXUIElementCreateApplication(pid: c_int) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, timeout: f32) -> c_int;
    fn AXUIElementCopyAttributeValue(
        element: *const CFType,
        attribute: *const CFString,
        value: *mut *mut CFType,
    ) -> c_int;
    fn AXUIElementSetAttributeValue(
        element: *const CFType,
        attribute: *const CFString,
        value: *const CFType,
    ) -> c_int;
    fn AXValueCreate(kind: u32, value: *const c_void) -> *mut CFType;
    fn AXValueGetValue(value: *const CFType, kind: u32, into: *mut c_void) -> u8;
    fn AXValueGetTypeID() -> usize;
    fn AXUIElementPerformAction(element: *const CFType, action: *const CFString) -> c_int;
    fn _AXUIElementGetWindow(element: *const CFType, window: *mut u32) -> c_int;
}

fn trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

fn is_ax_element(value: &CFType) -> bool {
    unsafe { CFGetTypeID(value) == AXUIElementGetTypeID() }
}

struct Element(CFRetained<CFType>);

impl Element {
    fn from_retained(raw: CFRetained<CFType>) -> Option<Self> {
        if !is_ax_element(&raw) {
            return None;
        }
        unsafe { AXUIElementSetMessagingTimeout(&*raw, ANSWER_SECONDS) };
        Some(Self(raw))
    }
    fn copy(&self, name: &str) -> Option<CFRetained<CFType>> {
        let name = CFString::from_str(name);
        let mut value: *mut CFType = std::ptr::null_mut();
        let status = unsafe { AXUIElementCopyAttributeValue(&*self.0, &*name, &mut value) };
        if status != 0 {
            return None;
        }
        NonNull::new(value).map(|value| unsafe { CFRetained::from_raw(value) })
    }

    fn flag(&self, name: &str) -> Option<bool> {
        Some(self.copy(name)?.downcast_ref::<CFBoolean>()?.as_bool())
    }

    fn text(&self, name: &str) -> Option<String> {
        Some(self.copy(name)?.downcast_ref::<CFString>()?.to_string())
    }

    fn set_value(&self, name: &str, value: &CFType) -> bool {
        let name = CFString::from_str(name);
        unsafe { AXUIElementSetAttributeValue(&*self.0, &*name, value) == 0 }
    }

    fn set(&self, name: &str, value: bool) -> bool {
        self.set_value(name, CFBoolean::new(value))
    }

    fn set_pair(&self, name: &str, kind: u32, pair: [i32; 2]) -> bool {
        let pair = pair.map(f64::from);
        let value = unsafe { AXValueCreate(kind, pair.as_ptr().cast()) };
        let Some(value) = NonNull::new(value) else {
            return false;
        };
        let value = unsafe { CFRetained::from_raw(value) };
        self.set_value(name, &value)
    }

    fn pair(&self, name: &str, kind: u32) -> Option<[i32; 2]> {
        let value = self.copy(name)?;
        let mut pair = [0f64; 2];
        let read = unsafe {
            CFGetTypeID(&*value) == AXValueGetTypeID()
                && AXValueGetValue(&*value, kind, pair.as_mut_ptr().cast()) != 0
        };
        read.then(|| pair.map(|side| side.round() as i32))
    }

    fn raise(&self) -> bool {
        let action = CFString::from_str("AXRaise");
        unsafe { AXUIElementPerformAction(&*self.0, &*action) == 0 }
    }

    fn number(&self) -> Option<u64> {
        let mut number = 0u32;
        let status = unsafe { _AXUIElementGetWindow(&*self.0, &mut number) };
        (status == 0 && number != 0).then_some(u64::from(number))
    }
}

impl WindowStep for Element {
    fn is_minimized(&self) -> bool {
        self.flag("AXMinimized") == Some(true)
    }

    fn unminimize(&self) -> bool {
        self.set("AXMinimized", false)
    }

    fn make_main(&self) -> bool {
        self.set("AXMain", true)
    }

    fn raise(&self) -> bool {
        Element::raise(self)
    }
}

impl Movable for Element {
    fn is_full_screen(&self) -> bool {
        self.flag("AXFullScreen") == Some(true)
    }

    fn is_minimized(&self) -> bool {
        WindowStep::is_minimized(self)
    }

    fn unminimize(&self) -> bool {
        WindowStep::unminimize(self)
    }

    fn minimize(&self) -> bool {
        self.set("AXMinimized", true)
    }

    fn move_to(&self, x: i32, y: i32) -> bool {
        self.set_pair("AXPosition", POINT, [x, y])
    }

    fn resize_to(&self, width: i32, height: i32) -> bool {
        self.set_pair("AXSize", SIZE, [width, height])
    }

    fn bounds(&self) -> Option<Bounds> {
        let [x, y] = self.pair("AXPosition", POINT)?;
        let [width, height] = self.pair("AXSize", SIZE)?;
        Some(Bounds::new(x, y, width, height))
    }
}

struct PlainSlot {
    count: usize,
    restore: bool,
}

#[derive(Default)]
struct PlainBook(Mutex<HashMap<u32, PlainSlot>>);

impl PlainBook {
    fn acquire(&self, pid: u32, disable: impl FnOnce() -> bool) {
        let mut map = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(slot) = map.get_mut(&pid) {
            slot.count += 1;
            return;
        }
        let restore = disable();
        map.insert(pid, PlainSlot { count: 1, restore });
    }

    fn release(&self, pid: u32, restore_fn: impl FnOnce()) {
        let mut map = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let last = {
            let Some(slot) = map.get_mut(&pid) else {
                return;
            };
            slot.count -= 1;
            slot.count == 0
        };
        if last
            && let Some(removed) = map.remove(&pid)
            && removed.restore
        {
            restore_fn();
        }
    }
}

struct Plain<'a> {
    book: &'a PlainBook,
    pid: u32,
}

impl<'a> Plain<'a> {
    fn of(book: &'a PlainBook, pid: u32) -> Self {
        book.acquire(pid, || {
            application(pid)
                .filter(|app| app.flag(FOR_SCREEN_READERS) == Some(true))
                .is_some_and(|app| app.set(FOR_SCREEN_READERS, false))
        });
        Self { book, pid }
    }
}

impl Drop for Plain<'_> {
    fn drop(&mut self) {
        self.book.release(self.pid, || {
            if let Some(app) = application(self.pid) {
                app.set(FOR_SCREEN_READERS, true);
            }
        });
    }
}

fn application(pid: u32) -> Option<Element> {
    if pid == std::process::id() {
        return None;
    }
    let pid = c_int::try_from(pid).ok()?;
    let raw = NonNull::new(unsafe { AXUIElementCreateApplication(pid) })?;
    Element::from_retained(unsafe { CFRetained::from_raw(raw) })
}

fn elements(pid: u32) -> Vec<Element> {
    let Some(app) = application(pid) else {
        return Vec::new();
    };
    let Some(list) = app.copy("AXWindows") else {
        return Vec::new();
    };
    let Some(array) = list.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    array
        .iter()
        .filter_map(Element::from_retained)
        .filter(|window| window.text("AXRole").as_deref() == Some("AXWindow"))
        .collect()
}

fn number(facts: &Facts, key: &str) -> Option<f64> {
    facts
        .get(&CFString::from_str(key))?
        .downcast_ref::<CFNumber>()?
        .as_f64()
}

fn bounds(facts: &Facts) -> Option<Bounds> {
    let found = facts
        .get(&CFString::from_str("kCGWindowBounds"))?
        .downcast::<CFDictionary>()
        .ok()?;
    let found: CFRetained<Facts> = unsafe { CFRetained::cast_unchecked(found) };
    let side = |key| number(&found, key).map(|value| value.round() as i32);
    Some(Bounds::new(side("X")?, side("Y")?, side("Width")?, side("Height")?))
}

fn read(options: u32) -> Vec<Found> {
    let Some(list) = (unsafe { CGWindowListCopyWindowInfo(options, 0) }) else {
        return Vec::new();
    };
    let list = unsafe { CFRetained::from_raw(list) };
    let one = |facts: CFRetained<Facts>| {
        let title = facts
            .get(&CFString::from_str("kCGWindowName"))
            .and_then(|name| name.downcast_ref::<CFString>().map(ToString::to_string));
        Some(Found {
            layer: number(&facts, "kCGWindowLayer")? as i64,
            alpha: number(&facts, "kCGWindowAlpha").unwrap_or(1.0),
            window: Window::new(number(&facts, "kCGWindowNumber")? as u64, title.unwrap_or_default(), number(&facts, "kCGWindowOwnerPID")? as u32, bounds(&facts)?, false, false).with_app(None),
        })
    };
    list.iter().filter_map(one).collect()
}

fn on_screen() -> Vec<Window> {
    in_sight(read(ON_SCREEN_ONLY | WITHOUT_THE_DESKTOP))
}

fn running(pid: u32) -> Option<Retained<AnyObject>> {
    let pid = c_int::try_from(pid).ok()?;
    let cls = AnyClass::get(c"NSRunningApplication")?;
    unsafe { msg_send![cls, runningApplicationWithProcessIdentifier: pid] }
}

fn has_a_dock_icon(pid: u32) -> bool {
    autoreleasepool(|_| {
        running(pid).is_some_and(|app| {
            let policy: isize = unsafe { msg_send![&*app, activationPolicy] };
            policy == WITH_A_DOCK_ICON
        })
    })
}

fn away(seen: &[Window]) -> Vec<Window> {
    let mut known: HashMap<u32, bool> = HashMap::new();
    out_of_sight(seen, read(WITHOUT_THE_DESKTOP), |pid| {
        *known.entry(pid).or_insert_with(|| has_a_dock_icon(pid))
    })
}

pub(crate) fn window_in_sight(pids: &[u32]) -> Option<u64> {
    on_screen()
        .into_iter()
        .find(|window| pids.contains(&window.pid))
        .map(|window| window.id)
}

pub(crate) fn first_other_pid() -> Option<c_int> {
    let own = std::process::id();
    on_screen()
        .into_iter()
        .find(|window| window.pid != own)
        .and_then(|window| c_int::try_from(window.pid).ok())
}

fn element(pid: u32, id: u64) -> Option<Element> {
    elements(pid).into_iter().find(|one| one.number() == Some(id))
}

fn owner(id: u64) -> Result<(u32, bool)> {
    let find = |windows: &[Window]| windows.iter().find(|one| one.id == id).map(|one| one.pid);
    let seen = on_screen();
    let found = find(&seen)
        .map(|pid| (pid, true))
        .or_else(|| find(&away(&seen)).map(|pid| (pid, false)));
    found
        .filter(|_| id != 0)
        .ok_or_else(|| Error::gone("there is no such window"))
}

fn exposed(pid: u32) -> HashMap<u64, Known> {
    elements(pid)
        .into_iter()
        .filter_map(|one| {
            let id = one.number()?;
            let known = Known {
                title: one.text("AXTitle"),
                minimized: one.flag("AXMinimized") == Some(true),
            };
            Some((id, known))
        })
        .collect()
}

fn describe(seen: Vec<Window>, unseen: Vec<Window>) -> Vec<Window> {
    let trusted = trusted();
    let mut windows = in_order(seen, unseen, |pid| {
        if trusted {
            exposed(pid)
        } else {
            HashMap::new()
        }
    });
    for window in &mut windows {
        window.app = c_int::try_from(window.pid).ok().and_then(program);
    }
    windows
}

fn activate(pid: u32, options: usize) -> bool {
    autoreleasepool(|_| {
        running(pid).is_some_and(|app| unsafe { msg_send![&*app, activateWithOptions: options] })
    })
}

fn bundle_to_reopen(pid: u32) -> Option<String> {
    autoreleasepool(|_| {
        let app = running(pid)?;
        let url: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, bundleURL] };
        let path: Option<Retained<AnyObject>> = unsafe { msg_send![&*url?, path] };
        let id: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, bundleIdentifier] };
        let path = path?.downcast::<NSString>().ok()?.to_string();
        let cls = AnyClass::get(c"NSRunningApplication")?;
        let copies: Retained<AnyObject> =
            unsafe { msg_send![cls, runningApplicationsWithBundleIdentifier: &*id?] };
        let count: usize = unsafe { msg_send![&*copies, count] };
        may_reopen(&path, count).then_some(path)
    })
}

fn show_again(bundle: &str) -> bool {
    Command::new("/usr/bin/open")
        .arg(bundle)
        .stdin(Stdio::null())
        .output()
        .is_ok_and(|done| done.status.success())
}

struct Target {
    pid: u32,
    id: u64,
    raised: bool,
    window: Option<Element>,
}

impl Reach for Target {
    fn trusted(&mut self) -> bool {
        trusted()
    }

    fn raise(&mut self) -> Option<bool> {
        let one = element(self.pid, self.id)?;
        self.raised = lift_window(&one);
        self.window = Some(one);
        Some(self.raised)
    }

    fn activate(&mut self) -> bool {
        let pid = self.pid;
        activate_window(self.window.as_ref(), self.raised, |raised| {
            let options = if raised { 0 } else { ALL_ITS_WINDOWS };
            activate(pid, options)
        })
    }

    fn reopen(&mut self) -> bool {
        bundle_to_reopen(self.pid).is_some_and(|bundle| show_again(&bundle))
    }
}

fn reach(id: u64) -> Result<(u32, Element)> {
    let (pid, _) = owner(id)?;
    if !trusted() {
        return Err(Error::os_permission(
            "accessibility",
            "macOS needs it to move windows",
        ));
    }
    let window = element(pid, id)
        .ok_or_else(|| Error::failed("the program does not let its window be reached"))?;
    unsafe { AXUIElementSetMessagingTimeout(&*window.0, MOVE_SECONDS) };
    Ok((pid, window))
}

#[derive(Default)]
pub struct System {
    plain: PlainBook,
}

fn front_window(process: i32) -> Option<Window> {
    let front = u32::try_from(process).ok()?;
    let window = on_screen().into_iter().find(|window| window.pid == front)?;
    describe(vec![window], Vec::new()).pop()
}

impl Desk for System {
    fn list(&self) -> Result<Vec<Window>> {
        let seen = on_screen();
        let unseen = away(&seen);
        Ok(describe(seen, unseen))
    }

    fn front(&self) -> Option<Window> {
        front_process().and_then(front_window)
    }

    fn follow(self: std::sync::Arc<Self>) -> Box<dyn Fn() -> Option<Window> + Send> {
        let watch = app_system_base::front::follow();
        Box::new(move || watch.process().and_then(front_window))
    }

    fn focus(&self, id: u64) -> Result<()> {
        let (pid, in_sight) = owner(id)?;
        let mut target = Target {
            pid,
            id,
            raised: false,
            window: None,
        };
        bring_forward(in_sight, &mut target)
    }

    fn owner(&self, id: u64) -> Option<u32> {
        owner(id).ok().map(|(pid, _)| pid)
    }

    fn place(&self, id: u64, bounds: Bounds) -> Result<Bounds> {
        let (pid, window) = reach(id)?;
        let _plain = Plain::of(&self.plain, pid);
        put(&window, bounds)
    }

    fn set_state(&self, id: u64, state: WindowState) -> Result<()> {
        if !matches!(state, WindowState::Minimized | WindowState::Restored) {
            return Err(Error::unsupported("macOS does not tell whether a window is maximized"));
        }
        let (_, window) = reach(id)?;
        turn(&window, state)
    }

    fn watch_flashes(&self, _: Told) -> Result<Subscription> {
        Err(Error::unsupported("the Dock does not tell about its icons"))
    }
}
