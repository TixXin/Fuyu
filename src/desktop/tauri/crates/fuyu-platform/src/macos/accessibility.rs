use std::ptr::NonNull;

use objc2::rc::autoreleasepool;
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGPreflightPostEventAccess;
use objc2_foundation::NSURL;

const MESSAGING_TIMEOUT_SECONDS: f32 = 0.5;
const WINDOW_TIMEOUT_SECONDS: f32 = 0.15;
const AX_ATTRIBUTE_UNSUPPORTED: i32 = -25_205;
const AX_NO_VALUE: i32 = -25_212;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const CFDictionary) -> u8;
    fn AXUIElementCreateSystemWide() -> *mut CFType;
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: *const CFType, attribute: *const CFString, value: *mut *mut CFType) -> i32;
    fn AXUIElementSetAttributeValue(element: *const CFType, attribute: *const CFString, value: *const CFType) -> i32;
    fn AXUIElementPerformAction(element: *const CFType, action: *const CFString) -> i32;
    fn AXUIElementGetTypeID() -> usize;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: *const CFType, kind: u32, out: *mut core::ffi::c_void) -> u8;
    fn CFGetTypeID(cf: *const CFType) -> usize;
    fn CFURLGetTypeID() -> usize;
}

fn is_ax_value(value: &CFType) -> bool {
    unsafe { CFGetTypeID(value) == AXValueGetTypeID() }
}

const AX_VALUE_POINT: u32 = 1;
const AX_VALUE_SIZE: u32 = 2;
const AX_VALUE_RECT: u32 = 3;

pub fn is_trusted() -> bool {
    unsafe { AXIsProcessTrusted() != 0 }
}

pub fn can_post_keys() -> bool {
    CGPreflightPostEventAccess()
}

fn read_attribute(element: &CFType, name: &str) -> Result<Option<CFRetained<CFType>>, i32> {
    let name = CFString::from_str(name);
    let mut value: *mut CFType = std::ptr::null_mut();
    match unsafe { AXUIElementCopyAttributeValue(element, &*name, &mut value) } {
        0 => Ok(NonNull::new(value).map(|value| unsafe { CFRetained::from_raw(value) })),
        AX_ATTRIBUTE_UNSUPPORTED | AX_NO_VALUE => Ok(None),
        status => Err(status),
    }
}

fn attribute(element: &CFType, name: &str) -> Option<CFRetained<CFType>> {
    read_attribute(element, name).ok().flatten()
}

pub fn ask_for_trust() -> bool {
    let key = CFString::from_static_str("AXTrustedCheckOptionPrompt");
    let options = CFDictionary::<CFString, CFBoolean>::from_slices(&[&*key], &[CFBoolean::new(true)]);
    let options: &CFDictionary = options.as_opaque();
    unsafe { AXIsProcessTrustedWithOptions(options) != 0 }
}

#[derive(Clone)]
pub struct Element(CFRetained<CFType>);

impl Element {
    pub fn application(pid: i32) -> Option<Self> {
        Self::application_with_timeout(pid, MESSAGING_TIMEOUT_SECONDS)
    }

    pub fn application_with_timeout(pid: i32, timeout: f32) -> Option<Self> {
        let element = unsafe { CFRetained::from_raw(NonNull::new(AXUIElementCreateApplication(pid))?) };
        unsafe { AXUIElementSetMessagingTimeout(&*element, timeout) };
        Some(Self(element))
    }

    fn elements(&self, name: &str) -> Vec<Element> {
        let Some(value) = attribute(&self.0, name) else {
            return Vec::new();
        };
        let Some(array) = value.downcast_ref::<CFArray>() else {
            return Vec::new();
        };
        let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
        array.iter().map(Element).collect()
    }

    pub fn element(&self, name: &str) -> Option<Element> {
        let value = attribute(&self.0, name)?;
        (unsafe { CFGetTypeID(&*value) == AXUIElementGetTypeID() }).then(|| Element(value))
    }

    pub fn parent(&self) -> Option<Element> {
        self.element("AXParent")
    }

    pub fn strings(&self, name: &str) -> Vec<String> {
        let Some(value) = attribute(&self.0, name) else {
            return Vec::new();
        };
        let Some(array) = value.downcast_ref::<CFArray>() else {
            return Vec::new();
        };
        let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
        array.iter().filter_map(|item| Some(item.downcast_ref::<CFString>()?.to_string())).collect()
    }

    pub fn children(&self) -> Vec<Element> {
        self.elements("AXChildren")
    }

    pub fn windows(&self) -> Vec<Element> {
        self.elements("AXWindows")
            .into_iter()
            .filter(|window| window.text("AXRole").as_deref() == Some("AXWindow"))
            .collect()
    }

    pub fn text(&self, name: &str) -> Option<String> {
        Some(attribute(&self.0, name)?.downcast_ref::<CFString>()?.to_string())
    }

    pub fn read_text(&self, name: &str) -> Result<Option<String>, i32> {
        Ok(read_attribute(&self.0, name)?.and_then(|value| Some(value.downcast_ref::<CFString>()?.to_string())))
    }

    fn value<T: Default>(&self, name: &str, kind: u32) -> Option<T> {
        let value = attribute(&self.0, name)?;
        if !is_ax_value(&value) {
            return None;
        }
        let mut out = T::default();
        let read = unsafe { AXValueGetValue(&*value, kind, (&mut out as *mut T).cast()) };
        (read != 0).then_some(out)
    }

    pub fn frame(&self) -> Option<CGRect> {
        if let Some(rect) = self.value::<CGRect>("AXFrame", AX_VALUE_RECT) {
            return Some(rect);
        }
        let origin = self.value::<CGPoint>("AXPosition", AX_VALUE_POINT)?;
        let size = self.value::<CGSize>("AXSize", AX_VALUE_SIZE)?;
        Some(CGRect { origin, size })
    }

    pub fn boolean(&self, name: &str) -> Option<bool> {
        Some(attribute(&self.0, name)?.downcast_ref::<CFBoolean>()?.as_bool())
    }

    pub fn set_boolean(&self, name: &str, value: bool) -> bool {
        let name = CFString::from_str(name);
        let flag = CFBoolean::new(value);
        let flag: &CFType = flag.as_ref();
        unsafe { AXUIElementSetAttributeValue(&*self.0, &*name, flag) == 0 }
    }

    pub fn perform(&self, action: &str) -> bool {
        let action = CFString::from_str(action);
        unsafe { AXUIElementPerformAction(&*self.0, &*action) == 0 }
    }

    pub fn raise_window(&self) -> bool {
        if self.boolean("AXMinimized") == Some(true) {
            let _ = self.set_boolean("AXMinimized", false);
        }
        let main = self.set_boolean("AXMain", true);
        let raised = self.perform("AXRaise");
        main || raised
    }

    pub fn url_path(&self, name: &str) -> Option<String> {
        let value = attribute(&self.0, name)?;
        if unsafe { CFGetTypeID(&*value) != CFURLGetTypeID() } {
            return None;
        }
        autoreleasepool(|_| {
            let url: &NSURL = unsafe { &*CFRetained::as_ptr(&value).as_ptr().cast::<NSURL>() };
            Some(url.path()?.to_string())
        })
    }
}

pub fn app_windows(pid: i32) -> Vec<(Element, String)> {
    if !is_trusted() {
        return Vec::new();
    }
    let Some(app) = Element::application_with_timeout(pid, WINDOW_TIMEOUT_SECONDS) else {
        return Vec::new();
    };
    app.windows()
        .into_iter()
        .map(|window| {
            let title = window.text("AXTitle").unwrap_or_default();
            (window, title)
        })
        .collect()
}

pub fn selected_text() -> Option<String> {
    if !is_trusted() {
        return None;
    }
    let system = unsafe { CFRetained::from_raw(NonNull::new(AXUIElementCreateSystemWide())?) };
    unsafe { AXUIElementSetMessagingTimeout(&*system, MESSAGING_TIMEOUT_SECONDS) };
    let focused = attribute(&system, "AXFocusedUIElement")?;
    let text = attribute(&focused, "AXSelectedText")?;
    Some(text.downcast_ref::<CFString>()?.to_string())
}

#[cfg(test)]
mod tests {
    use objc2_core_foundation::CFString;

    use super::{is_ax_value, selected_text};

    #[test]
    fn reading_the_selection_never_fails_hard() {
        let _ = selected_text();
    }

    #[test]
    fn rejects_non_ax_value_cftypes() {
        let text = CFString::from_static_str("not-an-ax-value");
        assert!(!is_ax_value(text.as_ref()));
    }
}
