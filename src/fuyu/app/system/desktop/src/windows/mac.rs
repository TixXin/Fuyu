use std::{
    collections::HashMap,
    ffi::{c_char, c_int, c_void},
    ptr::NonNull,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_desktop::windows::{Bounds, Window};
use objc2_core_foundation::{
    CFArray, CFBoolean, CFDictionary, CFNumber, CFRetained, CFString, CFType,
};

use super::{Desk, flash::Told};
use crate::apps::{front_process, program};

const ON_SCREEN_ONLY: u32 = 1;
const WITHOUT_THE_DESKTOP: u32 = 1 << 4;
const SMALLEST_SIDE: i32 = 8;
const ANSWER_SECONDS: f32 = 0.3;
const ACTIVATE_ALL: usize = 1 << 1;

type Facts = CFDictionary<CFString, CFType>;
type Id = *mut c_void;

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

#[link(name = "objc")]
unsafe extern "C" {
    fn objc_getClass(name: *const c_char) -> Id;
    fn sel_registerName(name: *const c_char) -> Id;
    fn objc_msgSend();
    fn objc_autoreleasePoolPush() -> *mut c_void;
    fn objc_autoreleasePoolPop(pool: *mut c_void);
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
    array.iter().map(Element).collect()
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

fn activate(pid: u32) {
    let Ok(pid) = c_int::try_from(pid) else {
        return;
    };
    unsafe {
        let pool = objc_autoreleasePoolPush();
        let find: unsafe extern "C" fn(Id, Id, c_int) -> Id =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let act: unsafe extern "C" fn(Id, Id, usize) -> bool =
            std::mem::transmute(objc_msgSend as unsafe extern "C" fn());
        let app = find(
            objc_getClass(c"NSRunningApplication".as_ptr()),
            sel_registerName(c"runningApplicationWithProcessIdentifier:".as_ptr()),
            pid,
        );
        if !app.is_null() {
            act(
                app,
                sel_registerName(c"activateWithOptions:".as_ptr()),
                ACTIVATE_ALL,
            );
        }
        objc_autoreleasePoolPop(pool);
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
        let window = on_screen()
            .into_iter()
            .find(|window| window.id == id)
            .ok_or_else(|| Error::gone("there is no such window on screen"))?;
        if !trusted() {
            return Err(Error::os_permission(
                "accessibility",
                "macOS needs it to switch windows",
            ));
        }
        let element = elements(window.pid)
            .into_iter()
            .find(|one| one.number() == Some(id));
        let raised = element.is_some_and(|one| {
            one.set("AXMain", true);
            one.raise()
        });
        activate(window.pid);
        if raised {
            Ok(())
        } else {
            Err(Error::failed("macOS did not bring the window forward"))
        }
    }

    fn watch_flashes(&self, _: Told) -> Result<Subscription> {
        Err(Error::unsupported("the Dock does not tell about its icons"))
    }
}
