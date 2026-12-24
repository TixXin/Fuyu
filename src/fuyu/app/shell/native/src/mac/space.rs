use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
};

use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType};

const LIBRARY: &CStr = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
const SHOWN: isize = 1;
const TOP: i32 = i32::MAX;
const FULL_SCREEN: i64 = 4;

type Connection = i32;
type Space = u64;
type Facts = CFDictionary<CFString, CFType>;

pub(super) struct TopSpace {
    connection: Connection,
    space: Space,
    add: unsafe extern "C" fn(Connection, *const c_void, *const c_void),
    destroy: Option<unsafe extern "C" fn(Connection, Space)>,
}

fn list(value: u64) -> Option<CFRetained<CFArray<CFNumber>>> {
    i64::try_from(value).ok().map(|value| CFArray::from_retained_objects(&[CFNumber::new_i64(value)]))
}

fn raw(list: &CFArray<CFNumber>) -> *const c_void {
    std::ptr::from_ref(list).cast()
}

fn library() -> Option<impl Fn(&CStr) -> Option<*mut c_void>> {
    let library = unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
    (!library.is_null()).then_some(move |name: &CStr| Some(unsafe { libc::dlsym(library, name.as_ptr()) }).filter(|found| !found.is_null()))
}

fn number(facts: &Facts, key: &str) -> Option<i64> {
    facts.get(&CFString::from_str(key))?.downcast_ref::<CFNumber>()?.as_i64()
}

fn display(facts: &Facts) -> Option<(String, bool)> {
    let name = facts.get(&CFString::from_str("Display Identifier"))?.downcast_ref::<CFString>()?.to_string();
    let shown = facts.get(&CFString::from_str("Current Space"))?.downcast::<CFDictionary>().ok()?;
    let shown: CFRetained<Facts> = unsafe { CFRetained::cast_unchecked(shown) };
    let kind = number(&shown, "type").or_else(|| {
        let spaces = facts.get(&CFString::from_str("Spaces"))?.downcast::<CFArray>().ok()?;
        let spaces: CFRetained<CFArray<Facts>> = unsafe { CFRetained::cast_unchecked(spaces) };
        let current = number(&shown, "ManagedSpaceID")?;
        spaces.iter().find(|space| number(space, "ManagedSpaceID") == Some(current)).and_then(|space| number(&space, "type"))
    });
    Some((name, kind == Some(FULL_SCREEN)))
}

pub(super) fn full_displays() -> Vec<(String, bool)> {
    let read = || {
        let find = library()?;
        let list = unsafe {
            let connect: unsafe extern "C" fn() -> Connection = std::mem::transmute(find(c"_CGSDefaultConnection")?);
            let copy: unsafe extern "C" fn(Connection) -> Option<NonNull<CFArray<Facts>>> = std::mem::transmute(find(c"CGSCopyManagedDisplaySpaces")?);
            CFRetained::from_raw(copy(connect())?)
        };
        Some(list.iter().filter_map(|facts| display(&facts)).collect())
    };
    read().unwrap_or_default()
}

impl TopSpace {
    pub(super) fn make() -> Option<Self> {
        let find = library()?;
        unsafe {
            let connect: unsafe extern "C" fn() -> Connection = std::mem::transmute(find(c"_CGSDefaultConnection")?);
            let create: unsafe extern "C" fn(Connection, isize, *const c_void) -> Space = std::mem::transmute(find(c"CGSSpaceCreate")?);
            let level: unsafe extern "C" fn(Connection, Space, i32) = std::mem::transmute(find(c"CGSSpaceSetAbsoluteLevel")?);
            let show: unsafe extern "C" fn(Connection, *const c_void) = std::mem::transmute(find(c"CGSShowSpaces")?);
            let add: unsafe extern "C" fn(Connection, *const c_void, *const c_void) = std::mem::transmute(find(c"CGSAddWindowsToSpaces")?);
            let destroy: Option<unsafe extern "C" fn(Connection, Space)> = find(c"CGSSpaceDestroy").map(|found| std::mem::transmute(found));
            let connection = connect();
            let space = create(connection, SHOWN, std::ptr::null());
            if space == 0 {
                return None;
            }
            level(connection, space, TOP);
            show(connection, raw(&*list(space)?));
            Some(Self { connection, space, add, destroy })
        }
    }

    pub(super) fn hold(&self, window: isize) -> bool {
        let (Some(windows), Some(spaces)) = (u64::try_from(window).ok().and_then(list), list(self.space)) else { return false };
        unsafe { (self.add)(self.connection, raw(&windows), raw(&spaces)) };
        true
    }
}

impl Drop for TopSpace {
    fn drop(&mut self) {
        if let Some(destroy) = self.destroy {
            unsafe { destroy(self.connection, self.space) };
        }
    }
}
