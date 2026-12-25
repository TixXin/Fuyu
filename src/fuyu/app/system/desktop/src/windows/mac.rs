use std::{collections::HashMap, ffi::c_int, ptr::NonNull};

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

mod forward;
#[cfg(test)]
mod tests;

use self::forward::{Reach, bring_forward};
use super::{Desk, flash::Told};
use crate::apps::{front_process, program};

const ON_SCREEN_ONLY: u32 = 1;
const WITHOUT_THE_DESKTOP: u32 = 1 << 4;
const ALL_ITS_WINDOWS: usize = 1;
const SMALLEST_SIDE: i32 = 8;
const ANSWER_SECONDS: f32 = 0.3;

type Facts = CFDictionary<CFString, CFType>;

#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(options: u32, beside: u32) -> Option<NonNull<CFArray<Facts>>>;
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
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

struct Element(CFRetained<CFType>);

impl Element {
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

fn elements(pid: u32) -> Vec<Element> {
    let Some(raw) = c_int::try_from(pid)
        .ok()
        .and_then(|pid| NonNull::new(unsafe { AXUIElementCreateApplication(pid) }))
    else {
        return Vec::new();
    };
    let app = Element(unsafe { CFRetained::from_raw(raw) });
    unsafe { AXUIElementSetMessagingTimeout(&*app.0, ANSWER_SECONDS) };
    let Some(list) = app.copy("AXWindows") else {
        return Vec::new();
    };
    let Some(array) = list.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    array
        .iter()
        .map(Element)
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

fn on_screen() -> Vec<Window> {
    let options = ON_SCREEN_ONLY | WITHOUT_THE_DESKTOP;
    let Some(list) = (unsafe { CGWindowListCopyWindowInfo(options, 0) }) else {
        return Vec::new();
    };
    let list = unsafe { CFRetained::from_raw(list) };
    let read = |facts: CFRetained<Facts>| {
        if number(&facts, "kCGWindowLayer")? != 0.0 {
            return None;
        }
        let pid = number(&facts, "kCGWindowOwnerPID")? as u32;
        let bounds = bounds(&facts)?;
        if bounds.width < SMALLEST_SIDE || bounds.height < SMALLEST_SIDE {
            return None;
        }
        let title = facts
            .get(&CFString::from_str("kCGWindowName"))
            .and_then(|name| name.downcast_ref::<CFString>().map(ToString::to_string));
        Some(Window {
            id: number(&facts, "kCGWindowNumber")? as u64,
            title: title.unwrap_or_default(),
            app: None,
            pid,
            bounds,
            minimized: false,
            maximized: false,
        })
    };
    list.iter().filter_map(read).collect()
}

pub(crate) fn first_other_pid() -> Option<c_int> {
    let own = std::process::id();
    on_screen()
        .into_iter()
        .find(|window| window.pid != own)
        .and_then(|window| c_int::try_from(window.pid).ok())
}

fn describe(windows: &mut [Window]) {
    let trusted = trusted();
    let mut titles: HashMap<u32, HashMap<u64, String>> = HashMap::new();
    for window in windows {
        window.app = c_int::try_from(window.pid).ok().and_then(program);
        if !trusted || !window.title.is_empty() {
            continue;
        }
        let known = titles.entry(window.pid).or_insert_with(|| {
            elements(window.pid)
                .into_iter()
                .filter_map(|one| Some((one.number()?, one.text("AXTitle")?)))
                .collect()
        });
        if let Some(title) = known.get(&window.id) {
            window.title = title.clone();
        }
    }
}

fn activate(pid: u32, options: usize) -> bool {
    let Ok(pid) = c_int::try_from(pid) else {
        return false;
    };
    autoreleasepool(|_| {
        let Some(cls) = AnyClass::get(c"NSRunningApplication") else {
            return false;
        };
        let app: Option<Retained<AnyObject>> =
            unsafe { msg_send![cls, runningApplicationWithProcessIdentifier: pid] };
        let Some(app) = app else {
            return false;
        };
        unsafe { msg_send![&*app, activateWithOptions: options] }
    })
}

struct Target {
    pid: u32,
    id: u64,
    raised: bool,
}

impl Reach for Target {
    fn trusted(&mut self) -> bool {
        trusted()
    }

    fn raise(&mut self) -> Option<bool> {
        let one = elements(self.pid)
            .into_iter()
            .find(|one| one.number() == Some(self.id))?;
        if one.flag("AXMinimized") == Some(true) {
            one.set("AXMinimized", false);
        }
        let main = one.set("AXMain", true);
        let raised = one.raise();
        self.raised = main || raised;
        Some(self.raised)
    }

    fn activate(&mut self) -> bool {
        let options = if self.raised { 0 } else { ALL_ITS_WINDOWS };
        activate(self.pid, options)
    }
}

#[derive(Default)]
pub struct System;

impl Desk for System {
    fn list(&self) -> Result<Vec<Window>> {
        let mut windows = on_screen();
        describe(&mut windows);
        Ok(windows)
    }

    fn front(&self) -> Option<Window> {
        let front = u32::try_from(front_process()?).ok()?;
        let window = on_screen().into_iter().find(|window| window.pid == front)?;
        let mut one = [window];
        describe(&mut one);
        one.into_iter().next()
    }

    fn focus(&self, id: u64) -> Result<()> {
        if id == 0 {
            return Err(Error::gone("there is no such window on screen"));
        }
        let window = on_screen()
            .into_iter()
            .find(|window| window.id == id)
            .ok_or_else(|| Error::gone("there is no such window on screen"))?;
        bring_forward(&mut Target {
            pid: window.pid,
            id,
            raised: false,
        })
    }

    fn watch_flashes(&self, _: Told) -> Result<Subscription> {
        Err(Error::unsupported("the Dock does not tell about its icons"))
    }
}
