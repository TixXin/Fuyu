use std::ffi::{CStr, c_char, c_void};

use app_system_base::{Error, Result};
use fuyu_system_desktop::accessibility::{Focused, Kind};

use super::{Focus, Reader};

const UTF8: u32 = 0x0800_0100;
const TIMEOUT_SECONDS: f32 = 0.5;

type CFTypeRef = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringCreateWithCString(
        allocator: CFTypeRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFTypeRef;
    fn CFStringGetCString(text: CFTypeRef, into: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFRelease(value: CFTypeRef);
}

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXUIElementCreateSystemWide() -> CFTypeRef;
    fn AXUIElementSetMessagingTimeout(element: CFTypeRef, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(
        element: CFTypeRef,
        attribute: CFTypeRef,
        value: *mut CFTypeRef,
    ) -> i32;
    fn AXUIElementGetPid(element: CFTypeRef, process: *mut i32) -> i32;
}

struct Held(CFTypeRef);

impl Drop for Held {
    fn drop(&mut self) {
        unsafe { CFRelease(self.0) };
    }
}

fn attribute(element: &Held, name: &CStr) -> Option<Held> {
    let name = Held(unsafe { CFStringCreateWithCString(std::ptr::null(), name.as_ptr(), UTF8) });
    let mut value = std::ptr::null();
    let status = unsafe { AXUIElementCopyAttributeValue(element.0, name.0, &mut value) };
    (status == 0 && !value.is_null()).then(|| Held(value))
}

fn text(element: &Held, name: &CStr) -> String {
    let Some(value) = attribute(element, name) else {
        return String::new();
    };
    let mut buffer = [0 as c_char; 128];
    let size = buffer.len() as isize;
    let copied = unsafe { CFStringGetCString(value.0, buffer.as_mut_ptr(), size, UTF8) };
    if copied == 0 {
        return String::new();
    }
    unsafe { CStr::from_ptr(buffer.as_ptr()) }
        .to_string_lossy()
        .into_owned()
}

fn kind(role: &str) -> Kind {
    match role {
        "AXTextField" | "AXSearchField" | "AXComboBox" => Kind::Edit,
        "AXTextArea" | "AXWebArea" => Kind::Document,
        "AXButton" | "AXCheckBox" | "AXRadioButton" | "AXPopUpButton" => Kind::Button,
        "AXList" | "AXMenu" | "AXMenuItem" | "AXOutline" | "AXRow" | "AXTable" | "AXTabGroup" => {
            Kind::List
        }
        _ => Kind::Other,
    }
}

#[derive(Default)]
pub struct System;

impl Focus for System {
    fn open_reader(&self) -> Reader {
        Box::new(read_focused)
    }
}

fn read_focused() -> Result<Focused> {
    if unsafe { AXIsProcessTrusted() } == 0 {
        return Err(Error::os_permission(
            "accessibility",
            "allow Fuyu under Privacy & Security, Accessibility",
        ));
    }
    let system = Held(unsafe { AXUIElementCreateSystemWide() });
    unsafe { AXUIElementSetMessagingTimeout(system.0, TIMEOUT_SECONDS) };
    let element = attribute(&system, c"AXFocusedUIElement")
        .ok_or_else(|| Error::not_found("nothing has the focus"))?;
    let mut process = 0i32;
    unsafe { AXUIElementGetPid(element.0, &mut process) };
    Ok(Focused {
        kind: kind(&text(&element, c"AXRole")),
        password: text(&element, c"AXSubrole") == "AXSecureTextField",
        own: process as u32 == std::process::id(),
    })
}
