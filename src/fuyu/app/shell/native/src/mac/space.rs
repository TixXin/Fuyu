use std::ffi::{CStr, c_void};

use objc2_core_foundation::{CFArray, CFNumber, CFRetained};

const LIBRARY: &CStr = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
const SHOWN: isize = 1;
const TOP: i32 = i32::MAX;

type Connection = i32;
type Space = u64;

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

impl TopSpace {
    pub(super) fn make() -> Option<Self> {
        unsafe {
            let library = libc::dlopen(LIBRARY.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL);
            if library.is_null() {
                return None;
            }
            let find = |name: &CStr| Some(libc::dlsym(library, name.as_ptr())).filter(|found| !found.is_null());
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
