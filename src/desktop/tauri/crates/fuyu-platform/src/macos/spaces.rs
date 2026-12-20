use std::{
    ffi::{c_void, CString},
    sync::OnceLock,
};

use block2::RcBlock;
use objc2::{rc::Retained, runtime::{AnyClass, AnyObject}};
use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};
use objc2_foundation::NSString;

const LIBRARY: &str = "/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
const USER_SPACE_TYPE: i64 = 0;
const FULLSCREEN_SPACE_TYPE: i64 = 4;

type Connection = i32;
type DefaultConnection = unsafe extern "C" fn() -> Connection;
type CopyManagedDisplaySpaces = unsafe extern "C" fn(Connection) -> *const c_void;
type CopyBestManagedDisplayForRect = unsafe extern "C" fn(Connection, CGRect) -> *const c_void;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Space {
    pub id: i64,
    pub user: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySpaces {
    pub display: String,
    pub current: i64,
    pub spaces: Vec<Space>,
}

struct Calls {
    connection: Connection,
    copy_spaces: CopyManagedDisplaySpaces,
    copy_display: CopyBestManagedDisplayForRect,
}

unsafe impl Send for Calls {}
unsafe impl Sync for Calls {}

fn symbol<T: Copy>(handle: *mut c_void, name: &str) -> Option<T> {
    let name = CString::new(name).ok()?;
    let found: *mut c_void = unsafe { libc::dlsym(handle, name.as_ptr()) };
    if found.is_null() {
        return None;
    }
    Some(unsafe { std::mem::transmute_copy::<*mut c_void, T>(&found) })
}

fn load() -> Option<Calls> {
    let library = CString::new(LIBRARY).ok()?;
    let handle = unsafe { libc::dlopen(library.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    if handle.is_null() {
        return None;
    }
    let default_connection: DefaultConnection = symbol(handle, "_CGSDefaultConnection")?;
    let copy_spaces: CopyManagedDisplaySpaces = symbol(handle, "CGSCopyManagedDisplaySpaces")?;
    let copy_display: CopyBestManagedDisplayForRect = symbol(handle, "CGSCopyBestManagedDisplayForRect")?;
    Some(Calls { connection: unsafe { default_connection() }, copy_spaces, copy_display })
}

fn calls() -> Option<&'static Calls> {
    static CALLS: OnceLock<Option<Calls>> = OnceLock::new();
    CALLS.get_or_init(load).as_ref()
}

fn value(info: &CFDictionary<CFString, CFType>, key: &str) -> Option<CFRetained<CFType>> {
    info.get(&CFString::from_str(key))
}

fn number(info: &CFDictionary<CFString, CFType>, key: &str) -> Option<i64> {
    value(info, key)?.downcast_ref::<CFNumber>()?.as_i64()
}

fn text(info: &CFDictionary<CFString, CFType>, key: &str) -> Option<String> {
    Some(value(info, key)?.downcast_ref::<CFString>()?.to_string())
}

fn dictionary(info: &CFDictionary<CFString, CFType>, key: &str) -> Option<CFRetained<CFDictionary<CFString, CFType>>> {
    let found = value(info, key)?.downcast::<CFDictionary>().ok()?;
    Some(unsafe { CFRetained::cast_unchecked(found) })
}

fn dictionaries(info: &CFDictionary<CFString, CFType>, key: &str) -> Vec<CFRetained<CFDictionary<CFString, CFType>>> {
    let Some(array) = value(info, key).and_then(|found| found.downcast::<CFArray>().ok()) else {
        return Vec::new();
    };
    let array: &CFArray<CFDictionary<CFString, CFType>> = unsafe { array.cast_unchecked() };
    array.iter().collect()
}

fn display_spaces(info: &CFDictionary<CFString, CFType>) -> Option<DisplaySpaces> {
    let display = text(info, "Display Identifier")?;
    let current = number(&*dictionary(info, "Current Space")?, "ManagedSpaceID")?;
    let spaces = dictionaries(info, "Spaces")
        .iter()
        .filter_map(|space| Some(Space { id: number(space, "ManagedSpaceID")?, user: number(space, "type").unwrap_or(USER_SPACE_TYPE) == USER_SPACE_TYPE }))
        .collect();
    Some(DisplaySpaces { display, current, spaces })
}

pub fn read_display_spaces() -> Vec<DisplaySpaces> {
    let Some(calls) = calls() else {
        return Vec::new();
    };
    let raw = unsafe { (calls.copy_spaces)(calls.connection) };
    let Some(raw) = std::ptr::NonNull::new(raw.cast_mut()) else {
        return Vec::new();
    };
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::from_raw(raw.cast()) };
    list.iter().filter_map(|info| display_spaces(&info)).collect()
}

fn current_space_is_fullscreen(info: &CFDictionary<CFString, CFType>, current_id: i64) -> bool {
    if let Some(current) = dictionary(info, "Current Space") {
        if let Some(kind) = number(&current, "type") {
            return kind == FULLSCREEN_SPACE_TYPE;
        }
    }
    dictionaries(info, "Spaces").iter().any(|space| {
        number(space, "ManagedSpaceID") == Some(current_id) && number(space, "type") == Some(FULLSCREEN_SPACE_TYPE)
    })
}

pub fn fullscreen_displays() -> Vec<(String, bool)> {
    let Some(calls) = calls() else {
        return Vec::new();
    };
    let raw = unsafe { (calls.copy_spaces)(calls.connection) };
    let Some(raw) = std::ptr::NonNull::new(raw.cast_mut()) else {
        return Vec::new();
    };
    let list: CFRetained<CFArray<CFDictionary<CFString, CFType>>> = unsafe { CFRetained::from_raw(raw.cast()) };
    list.iter()
        .filter_map(|info| {
            let display = text(&info, "Display Identifier")?;
            let current = number(&*dictionary(&info, "Current Space")?, "ManagedSpaceID")?;
            Some((display, current_space_is_fullscreen(&info, current)))
        })
        .collect()
}

pub fn display_for_rect(x: f64, y: f64, width: f64, height: f64) -> Option<String> {
    let calls = calls()?;
    let rect = CGRect { origin: CGPoint { x, y }, size: CGSize { width, height } };
    let raw = unsafe { (calls.copy_display)(calls.connection, rect) };
    let raw = std::ptr::NonNull::new(raw.cast_mut())?;
    let name: CFRetained<CFString> = unsafe { CFRetained::from_raw(raw.cast()) };
    Some(name.to_string())
}

pub fn watch_space_changes(on_change: fn()) -> Result<(), String> {
    static WATCHING: OnceLock<()> = OnceLock::new();
    if WATCHING.set(()).is_err() {
        return Err("Desktop switches are already watched.".to_string());
    }
    let Some(workspace_cls) = AnyClass::get(c"NSWorkspace") else {
        return Err("NSWorkspace class unavailable.".to_string());
    };
    let workspace: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![workspace_cls, sharedWorkspace] };
    let Some(workspace) = workspace else {
        return Err("Failed to get the shared NSWorkspace.".to_string());
    };
    let center: Option<Retained<AnyObject>> = unsafe { objc2::msg_send![&*workspace, notificationCenter] };
    let Some(center) = center else {
        return Err("Failed to get the NSWorkspace notification center.".to_string());
    };
    let name = NSString::from_str("NSWorkspaceActiveSpaceDidChangeNotification");
    let handler = RcBlock::new(move |_note: *mut AnyObject| on_change());
    let observer: Option<Retained<AnyObject>> = unsafe {
        objc2::msg_send![
            &*center,
            addObserverForName: &*name,
            object: std::ptr::null::<AnyObject>(),
            queue: std::ptr::null::<AnyObject>(),
            usingBlock: &*handler
        ]
    };
    let Some(observer) = observer else {
        return Err("Failed to observe desktop switches.".to_string());
    };
    std::mem::forget(observer);
    Ok(())
}
