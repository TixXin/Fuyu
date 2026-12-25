use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
    sync::OnceLock,
};

use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};

use crate::screen::Pixels;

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

fn handle() -> Option<*mut c_void> {
    static HANDLE: OnceLock<usize> = OnceLock::new();
    let address = *HANDLE.get_or_init(|| unsafe { libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) } as usize);
    (address != 0).then_some(address as *mut c_void)
}

fn find_symbol(name: &CStr) -> Option<*mut c_void> {
    let library = handle()?;
    let found = unsafe { libc::dlsym(library, name.as_ptr()) };
    (!found.is_null()).then_some(found)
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
        let list = unsafe {
            let connect: unsafe extern "C" fn() -> Connection = std::mem::transmute(find_symbol(c"_CGSDefaultConnection")?);
            let copy: unsafe extern "C" fn(Connection) -> Option<NonNull<CFArray<Facts>>> = std::mem::transmute(find_symbol(c"CGSCopyManagedDisplaySpaces")?);
            CFRetained::from_raw(copy(connect())?)
        };
        Some(list.iter().filter_map(|facts| display(&facts)).collect())
    };
    read().unwrap_or_default()
}

pub(super) fn display_name(area: Pixels) -> Option<String> {
    let rect = CGRect {
        origin: CGPoint { x: f64::from(area.left), y: f64::from(area.top) },
        size: CGSize { width: f64::from(area.width()), height: f64::from(area.height()) },
    };
    unsafe {
        let connect: unsafe extern "C" fn() -> Connection = std::mem::transmute(find_symbol(c"_CGSDefaultConnection")?);
        let copy: unsafe extern "C" fn(Connection, CGRect) -> Option<NonNull<CFString>> = std::mem::transmute(find_symbol(c"CGSCopyBestManagedDisplayForRect")?);
        Some(CFRetained::from_raw(copy(connect(), rect)?).to_string())
    }
}

pub(super) fn allow_background_cursor() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| {
        let run = || unsafe {
            let connect: unsafe extern "C" fn() -> Connection = std::mem::transmute(find_symbol(c"_CGSDefaultConnection")?);
            let set_property: unsafe extern "C" fn(Connection, Connection, *const CFString, *const c_void) -> i32 =
                std::mem::transmute(find_symbol(c"CGSSetConnectionProperty")?);
            let true_slot = libc::dlsym(libc::RTLD_DEFAULT, c"kCFBooleanTrue".as_ptr()).cast::<*const c_void>();
            if true_slot.is_null() || (*true_slot).is_null() {
                return None;
            }
            let connection = connect();
            let key = CFString::from_str("SetsCursorInBackground");
            Some(set_property(connection, connection, std::ptr::from_ref(&*key), *true_slot) == 0)
        };
        run().unwrap_or(false)
    })
}

impl TopSpace {
    pub(super) fn make() -> Option<Self> {
        unsafe {
            let connect: unsafe extern "C" fn() -> Connection = std::mem::transmute(find_symbol(c"_CGSDefaultConnection")?);
            let create: unsafe extern "C" fn(Connection, isize, *const c_void) -> Space = std::mem::transmute(find_symbol(c"CGSSpaceCreate")?);
            let level: unsafe extern "C" fn(Connection, Space, i32) = std::mem::transmute(find_symbol(c"CGSSpaceSetAbsoluteLevel")?);
            let show: unsafe extern "C" fn(Connection, *const c_void) = std::mem::transmute(find_symbol(c"CGSShowSpaces")?);
            let add: unsafe extern "C" fn(Connection, *const c_void, *const c_void) = std::mem::transmute(find_symbol(c"CGSAddWindowsToSpaces")?);
            let destroy: Option<unsafe extern "C" fn(Connection, Space)> = find_symbol(c"CGSSpaceDestroy").map(|found| std::mem::transmute(found));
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
        if window <= 0 {
            return false;
        }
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
