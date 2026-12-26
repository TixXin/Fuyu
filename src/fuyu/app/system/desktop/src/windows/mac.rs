use std::{
    collections::HashMap,
    ffi::c_int,
    process::{Command, Stdio},
    ptr::NonNull,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_desktop::windows::{Bounds, Window};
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
mod sight;
#[cfg(test)]
mod tests;

use self::{
    forward::{Reach, WindowStep, activate_window, bring_forward, lift_window, may_reopen},
    sight::{Found, Known, in_order, in_sight, out_of_sight},
};
use super::{Desk, flash::Told};
use crate::apps::{front_process, program};

const ON_SCREEN_ONLY: u32 = 1;
const WITHOUT_THE_DESKTOP: u32 = 1 << 4;
const ALL_ITS_WINDOWS: usize = 1;
const WITH_A_DOCK_ICON: isize = 0;
const ANSWER_SECONDS: f32 = 0.3;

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

    fn set(&self, name: &str, value: bool) -> bool {
        let name = CFString::from_str(name);
        let flag: &CFType = CFBoolean::new(value);
        unsafe { AXUIElementSetAttributeValue(&*self.0, &*name, flag) == 0 }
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
    Some(Bounds {
        x: side("X")?,
        y: side("Y")?,
        width: side("Width")?,
        height: side("Height")?,
    })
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
            window: Window {
                id: number(&facts, "kCGWindowNumber")? as u64,
                title: title.unwrap_or_default(),
                app: None,
                pid: number(&facts, "kCGWindowOwnerPID")? as u32,
                bounds: bounds(&facts)?,
                minimized: false,
                maximized: false,
            },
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

pub(crate) fn first_other_pid() -> Option<c_int> {
    let own = std::process::id();
    on_screen()
        .into_iter()
        .find(|window| window.pid != own)
        .and_then(|window| c_int::try_from(window.pid).ok())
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
        let one = elements(self.pid)
            .into_iter()
            .find(|one| one.number() == Some(self.id))?;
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

#[derive(Default)]
pub struct System;

impl Desk for System {
    fn list(&self) -> Result<Vec<Window>> {
        let seen = on_screen();
        let unseen = away(&seen);
        Ok(describe(seen, unseen))
    }

    fn front(&self) -> Option<Window> {
        let front = u32::try_from(front_process()?).ok()?;
        let window = on_screen().into_iter().find(|window| window.pid == front)?;
        describe(vec![window], Vec::new()).pop()
    }

    fn focus(&self, id: u64) -> Result<()> {
        if id == 0 {
            return Err(Error::gone("there is no such window"));
        }
        let seen = on_screen();
        let here = seen.iter().find(|window| window.id == id).map(|w| w.pid);
        let pid = here
            .or_else(|| {
                let unseen = away(&seen);
                unseen.iter().find(|window| window.id == id).map(|w| w.pid)
            })
            .ok_or_else(|| Error::gone("there is no such window"))?;
        let mut target = Target {
            pid,
            id,
            raised: false,
            window: None,
        };
        bring_forward(here.is_some(), &mut target)
    }

    fn owner(&self, id: u64) -> Option<u32> {
        let seen = on_screen();
        let here = seen.iter().find(|window| window.id == id).map(|window| window.pid);
        here.or_else(|| away(&seen).iter().find(|window| window.id == id).map(|window| window.pid))
    }

    fn place(&self, _id: u64, _bounds: Bounds) -> Result<Bounds> {
        Err(Error::unsupported("macOS does not move windows yet"))
    }

    fn watch_flashes(&self, _: Told) -> Result<Subscription> {
        Err(Error::unsupported("the Dock does not tell about its icons"))
    }
}
