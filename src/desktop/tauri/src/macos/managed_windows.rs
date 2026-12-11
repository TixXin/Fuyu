use std::{collections::HashMap, ptr::NonNull};

use objc2::{
    msg_send,
    rc::{autoreleasepool, Retained},
    runtime::{AnyClass, AnyObject},
};
use objc2_core_foundation::{CFArray, CFBoolean, CFDictionary, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::{
    kCGWindowBounds, kCGWindowLayer, kCGWindowName, kCGWindowNumber, kCGWindowOwnerName, kCGWindowOwnerPID,
    CGDirectDisplayID, CGDisplayBounds, CGGetActiveDisplayList, CGMainDisplayID, CGWindowListCopyWindowInfo,
    CGWindowListOption,
};
use objc2_foundation::{NSRect, NSString};

use crate::plugin_kernel::windows_manage_layout::{ManagedRect, NativeDisplay, NativeWindowInfo};

use super::{
    accessibility, apps,
    fullscreen::{bounds, number},
};

const MESSAGING_TIMEOUT_SECONDS: f32 = 0.3;
const MAX_DISPLAYS: usize = 16;
const MIN_EDGE: f64 = 8.0;
const AX_VALUE_POINT: u32 = 1;
const AX_VALUE_SIZE: u32 = 2;

#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {
    fn AXUIElementCreateApplication(pid: i32) -> *mut CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, timeout: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: *const CFType, attribute: *const CFString, value: *mut *mut CFType) -> i32;
    fn AXUIElementSetAttributeValue(element: *const CFType, attribute: *const CFString, value: *const CFType) -> i32;
    fn AXUIElementPerformAction(element: *const CFType, action: *const CFString) -> i32;
    fn AXValueCreate(kind: u32, value: *const core::ffi::c_void) -> *mut CFType;
    fn AXValueGetTypeID() -> usize;
    fn AXValueGetValue(value: *const CFType, kind: u32, out: *mut core::ffi::c_void) -> u8;
    fn CFGetTypeID(cf: *const CFType) -> usize;
    fn _AXUIElementGetWindow(element: *const CFType, window: *mut u32) -> i32;
}

struct AxWindow(CFRetained<CFType>);

impl AxWindow {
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

    fn value<T: Default>(&self, name: &str, kind: u32) -> Option<T> {
        let value = self.copy(name)?;
        if unsafe { CFGetTypeID(&*value) != AXValueGetTypeID() } {
            return None;
        }
        let mut out = T::default();
        let read = unsafe { AXValueGetValue(&*value, kind, (&mut out as *mut T).cast()) };
        (read != 0).then_some(out)
    }

    fn frame(&self) -> Option<ManagedRect> {
        let origin = self.value::<CGPoint>("AXPosition", AX_VALUE_POINT)?;
        let size = self.value::<CGSize>("AXSize", AX_VALUE_SIZE)?;
        Some(ManagedRect::new(origin.x, origin.y, size.width, size.height))
    }

    fn set(&self, name: &str, value: &CFType) -> bool {
        let name = CFString::from_str(name);
        unsafe { AXUIElementSetAttributeValue(&*self.0, &*name, value) == 0 }
    }

    fn set_flag(&self, name: &str, value: bool) -> bool {
        let flag = CFBoolean::new(value);
        self.set(name, flag.as_ref())
    }

    fn set_value<T>(&self, name: &str, kind: u32, value: &T) -> bool {
        let Some(raw) = NonNull::new(unsafe { AXValueCreate(kind, (value as *const T).cast()) }) else {
            return false;
        };
        let value = unsafe { CFRetained::from_raw(raw) };
        self.set(name, &value)
    }

    fn perform(&self, action: &str) -> bool {
        let action = CFString::from_str(action);
        unsafe { AXUIElementPerformAction(&*self.0, &*action) == 0 }
    }

    fn number(&self) -> Option<u64> {
        let mut number = 0u32;
        let status = unsafe { _AXUIElementGetWindow(&*self.0, &mut number) };
        (status == 0 && number != 0).then_some(u64::from(number))
    }
}

fn app_windows(pid: i32) -> Vec<AxWindow> {
    let Some(raw) = NonNull::new(unsafe { AXUIElementCreateApplication(pid) }) else {
        return Vec::new();
    };
    let app = AxWindow(unsafe { CFRetained::from_raw(raw) });
    unsafe { AXUIElementSetMessagingTimeout(&*app.0, MESSAGING_TIMEOUT_SECONDS) };
    let Some(list) = app.copy("AXWindows") else {
        return Vec::new();
    };
    let Some(array) = list.downcast_ref::<CFArray>() else {
        return Vec::new();
    };
    let array: &CFArray<CFType> = unsafe { array.cast_unchecked() };
    array
        .iter()
        .map(AxWindow)
        .filter(|window| window.text("AXRole").as_deref() == Some("AXWindow"))
        .collect()
}

fn ax_window(pid: u32, id: u64) -> Result<AxWindow, String> {
    let pid = i32::try_from(pid).map_err(|_| "The window's app is gone.".to_owned())?;
    app_windows(pid)
        .into_iter()
        .find(|window| window.number() == Some(id))
        .ok_or_else(|| "macOS did not expose that window through accessibility.".to_owned())
}

fn screen_frames() -> HashMap<u32, (NSRect, f64)> {
    autoreleasepool(|_| {
        let mut found = HashMap::new();
        let Some(class) = AnyClass::get(c"NSScreen") else {
            return found;
        };
        let screens: Option<Retained<AnyObject>> = unsafe { msg_send![class, screens] };
        let Some(screens) = screens else {
            return found;
        };
        let count: usize = unsafe { msg_send![&*screens, count] };
        let key = NSString::from_str("NSScreenNumber");
        for index in 0..count {
            let screen: Option<Retained<AnyObject>> = unsafe { msg_send![&*screens, objectAtIndex: index] };
            let Some(screen) = screen else { continue };
            let description: Option<Retained<AnyObject>> = unsafe { msg_send![&*screen, deviceDescription] };
            let Some(description) = description else { continue };
            let value: Option<Retained<AnyObject>> = unsafe { msg_send![&*description, objectForKey: &*key] };
            let Some(value) = value else { continue };
            let id: u32 = unsafe { msg_send![&*value, unsignedIntValue] };
            let visible: NSRect = unsafe { msg_send![&*screen, visibleFrame] };
            let scale: f64 = unsafe { msg_send![&*screen, backingScaleFactor] };
            found.insert(id, (visible, scale));
        }
        found
    })
}

fn to_managed(rect: CGRect) -> ManagedRect {
    ManagedRect::new(rect.origin.x, rect.origin.y, rect.size.width, rect.size.height)
}

pub(crate) fn displays() -> Vec<NativeDisplay> {
    let mut ids: [CGDirectDisplayID; MAX_DISPLAYS] = [0; MAX_DISPLAYS];
    let mut count: u32 = 0;
    if unsafe { CGGetActiveDisplayList(MAX_DISPLAYS as u32, ids.as_mut_ptr(), &mut count) }.0 != 0 {
        return Vec::new();
    }
    let main = CGMainDisplayID();
    let main_height = CGDisplayBounds(main).size.height;
    let screens = screen_frames();
    ids.iter()
        .take(count as usize)
        .map(|&id| {
            let bounds = to_managed(CGDisplayBounds(id));
            let (work, scale) = screens.get(&id).map_or((bounds, 1.0), |(visible, scale)| {
                let top = main_height - (visible.origin.y + visible.size.height);
                (ManagedRect::new(visible.origin.x, top, visible.size.width, visible.size.height), *scale)
            });
            NativeDisplay { id: id.to_string(), bounds, work, scale, unit: 1.0, primary: id == main, origin: (0.0, 0.0) }
        })
        .collect()
}

pub(crate) fn os_ready() -> bool {
    accessibility::is_trusted()
}

fn text_of(info: &CFDictionary<CFString, CFType>, key: &CFString) -> String {
    info.get(key)
        .and_then(|value| value.downcast_ref::<CFString>().map(|text| text.to_string()))
        .unwrap_or_default()
}

fn on_screen() -> Vec<NativeWindowInfo> {
    let options = CGWindowListOption::OptionOnScreenOnly | CGWindowListOption::ExcludeDesktopElements;
    let Some(list) = CGWindowListCopyWindowInfo(options, 0) else {
        return Vec::new();
    };
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::cast_unchecked(list) };
    let (layer_key, pid_key, bounds_key, number_key, owner_key, name_key) =
        unsafe { (kCGWindowLayer, kCGWindowOwnerPID, kCGWindowBounds, kCGWindowNumber, kCGWindowOwnerName, kCGWindowName) };
    let front = apps::frontmost_pid();
    let mut seen_front = false;
    list.iter()
        .filter(|info| number(info, layer_key) == Some(0))
        .filter_map(|info| {
            let pid = i32::try_from(number(&info, pid_key)?).ok()?;
            let area = bounds(&info, bounds_key)?;
            if area.width < MIN_EDGE || area.height < MIN_EDGE {
                return None;
            }
            let focused = !seen_front && front == Some(pid);
            seen_front |= focused;
            Some(NativeWindowInfo {
                id: u64::try_from(number(&info, number_key)?).ok()?,
                pid: u32::try_from(pid).ok()?,
                app: text_of(&info, owner_key),
                exe: apps::path(pid).unwrap_or_default(),
                title: text_of(&info, name_key),
                frame: ManagedRect::new(area.x, area.y, area.width, area.height),
                focused,
                minimized: false,
                maximized: false,
            })
        })
        .collect()
}

fn fill_titles(windows: &mut [NativeWindowInfo]) {
    if !accessibility::is_trusted() {
        return;
    }
    let mut titles: HashMap<u32, HashMap<u64, String>> = HashMap::new();
    for window in windows.iter_mut().filter(|window| window.title.trim().is_empty()) {
        let known = titles.entry(window.pid).or_insert_with(|| {
            i32::try_from(window.pid)
                .map(|pid| {
                    app_windows(pid)
                        .into_iter()
                        .filter_map(|ax| Some((ax.number()?, ax.text("AXTitle").unwrap_or_default())))
                        .collect()
                })
                .unwrap_or_default()
        });
        if let Some(title) = known.get(&window.id) {
            window.title = title.clone();
        }
    }
}

fn minimized_windows() -> Vec<NativeWindowInfo> {
    if !accessibility::is_trusted() {
        return Vec::new();
    }
    apps::regular_apps()
        .into_iter()
        .filter_map(|(pid, exe)| Some((i32::try_from(pid).ok()?, pid, exe)))
        .flat_map(|(raw_pid, pid, exe)| {
            let name = apps::display_name(raw_pid).unwrap_or_default();
            let bundle = apps::path(raw_pid).unwrap_or(exe);
            app_windows(raw_pid)
                .into_iter()
                .filter(|window| window.flag("AXMinimized") == Some(true))
                .filter_map(move |window| {
                    Some(NativeWindowInfo {
                        id: window.number()?,
                        pid,
                        app: name.clone(),
                        exe: bundle.clone(),
                        title: window.text("AXTitle").unwrap_or_default(),
                        frame: window.frame()?,
                        focused: false,
                        minimized: true,
                        maximized: false,
                    })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

pub(crate) fn windows(include_minimized: bool) -> Vec<NativeWindowInfo> {
    let mut found = on_screen();
    fill_titles(&mut found);
    if include_minimized {
        found.extend(minimized_windows());
    }
    found
}

pub(crate) fn window(id: u64) -> Option<NativeWindowInfo> {
    let mut found: Vec<NativeWindowInfo> = on_screen().into_iter().filter(|window| window.id == id).collect();
    if found.is_empty() {
        return minimized_windows().into_iter().find(|window| window.id == id);
    }
    fill_titles(&mut found);
    found.pop()
}

fn lookup(id: u64) -> Result<(NativeWindowInfo, AxWindow), String> {
    let info = window(id).ok_or_else(|| "The window is gone.".to_owned())?;
    let ax = ax_window(info.pid, id)?;
    Ok((info, ax))
}

pub(crate) fn focus(id: u64) -> Result<(), String> {
    let (info, ax) = lookup(id)?;
    if ax.flag("AXMinimized") == Some(true) {
        let _ = ax.set_flag("AXMinimized", false);
    }
    let raised = ax.perform("AXRaise");
    let _ = ax.set_flag("AXMain", true);
    let activated = i32::try_from(info.pid).is_ok_and(apps::activate_main_window);
    if raised || activated {
        Ok(())
    } else {
        Err("macOS did not bring that window to the front.".to_owned())
    }
}

pub(crate) fn minimize(id: u64) -> Result<(), String> {
    let (_, ax) = lookup(id)?;
    if ax.set_flag("AXMinimized", true) {
        Ok(())
    } else {
        Err("macOS did not minimize that window.".to_owned())
    }
}

pub(crate) fn set_frame(id: u64, frame: ManagedRect) -> Result<(), String> {
    let (_, ax) = lookup(id)?;
    if ax.flag("AXFullScreen") == Some(true) {
        return Err("A full-screen window cannot be moved or resized.".to_owned());
    }
    if ax.flag("AXMinimized") == Some(true) {
        let _ = ax.set_flag("AXMinimized", false);
    }
    let origin = CGPoint { x: frame.x, y: frame.y };
    let size = CGSize { width: frame.width, height: frame.height };
    let moved = ax.set_value("AXPosition", AX_VALUE_POINT, &origin);
    let sized = ax.set_value("AXSize", AX_VALUE_SIZE, &size);
    let _ = ax.set_value("AXPosition", AX_VALUE_POINT, &origin);
    if moved || sized {
        Ok(())
    } else {
        Err("macOS did not let Fuyu move that window.".to_owned())
    }
}
