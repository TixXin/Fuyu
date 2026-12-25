use std::{
    ffi::{CStr, c_void},
    ptr::NonNull,
    sync::{Mutex, OnceLock, PoisonError},
};

use objc2_core_foundation::{CFArray, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGPoint, CGRect, CGSize};

pub use crate::rules::mac::{
    DisplaySpaces, SpaceDirection, SpaceEntry, SpaceSwitch, pick_display_spaces, space_switched,
    switch_between,
};
use crate::screen::Pixels;

const LIBRARY: &CStr = c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics";
const SHOWN: isize = 1;
const TOP: i32 = i32::MAX;
const USER_SPACE: i64 = 0;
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

fn parse_display_spaces(facts: &Facts) -> Option<DisplaySpaces> {
    let display = facts
        .get(&CFString::from_str("Display Identifier"))?
        .downcast_ref::<CFString>()?
        .to_string();
    if display.is_empty() {
        return None;
    }
    let shown = facts
        .get(&CFString::from_str("Current Space"))?
        .downcast::<CFDictionary>()
        .ok()?;
    let shown: CFRetained<Facts> = unsafe { CFRetained::cast_unchecked(shown) };
    let current = number(&shown, "ManagedSpaceID")?;
    let spaces = facts
        .get(&CFString::from_str("Spaces"))
        .and_then(|found| found.downcast::<CFArray>().ok())
        .map(|list| {
            let list: CFRetained<CFArray<CFType>> = unsafe { CFRetained::cast_unchecked(list) };
            list.iter()
                .filter_map(|item| {
                    let space = item.downcast::<CFDictionary>().ok()?;
                    let space: CFRetained<Facts> = unsafe { CFRetained::cast_unchecked(space) };
                    Some(SpaceEntry {
                        id: number(&space, "ManagedSpaceID")?,
                        user: number(&space, "type").unwrap_or(USER_SPACE) == USER_SPACE,
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    Some(DisplaySpaces {
        display,
        current,
        spaces,
    })
}

#[must_use]
pub fn read_display_spaces() -> Vec<DisplaySpaces> {
    let read = || {
        let list = unsafe {
            let connect: unsafe extern "C" fn() -> Connection =
                std::mem::transmute(find_symbol(c"_CGSDefaultConnection")?);
            let copy: unsafe extern "C" fn(Connection) -> Option<NonNull<CFArray<Facts>>> =
                std::mem::transmute(find_symbol(c"CGSCopyManagedDisplaySpaces")?);
            CFRetained::from_raw(copy(connect())?)
        };
        Some(list.iter().filter_map(|facts| parse_display_spaces(&facts)).collect())
    };
    read().unwrap_or_default()
}

pub struct Spaces {
    last: Mutex<Vec<DisplaySpaces>>,
}

impl Spaces {
    #[must_use]
    pub fn now() -> Self {
        Self {
            last: Mutex::new(read_display_spaces()),
        }
    }

    #[must_use]
    pub fn switched(&self, island_area: Option<Pixels>) -> Option<SpaceSwitch> {
        let next = read_display_spaces();
        if next.is_empty() {
            return None;
        }
        let display = island_area
            .filter(|area| !area.is_empty())
            .and_then(display_name);
        let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
        let switched = space_switched(&last, &next, display.as_deref());
        *last = next;
        switched
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry_dict(id: i64, kind: Option<i64>) -> CFRetained<Facts> {
        let id_key = CFString::from_str("ManagedSpaceID");
        let id_val: CFRetained<CFType> = CFNumber::new_i64(id).into();
        match kind {
            Some(kind) => {
                let kind_key = CFString::from_str("type");
                let kind_val: CFRetained<CFType> = CFNumber::new_i64(kind).into();
                CFDictionary::from_slices(&[&*id_key, &*kind_key], &[&*id_val, &*kind_val])
            }
            None => CFDictionary::from_slices(&[&*id_key], &[&*id_val]),
        }
    }

    #[test]
    fn managed_display_dictionary_parses_user_and_fullscreen_spaces() {
        let current = entry_dict(20, Some(0));
        let s1 = entry_dict(10, None);
        let s2 = entry_dict(20, Some(0));
        let s3 = entry_dict(99, Some(FULL_SCREEN));
        let s4 = entry_dict(30, Some(0));
        let spaces = CFArray::from_retained_objects(&[s1, s2, s3, s4]);

        let k_display = CFString::from_str("Display Identifier");
        let k_current = CFString::from_str("Current Space");
        let k_spaces = CFString::from_str("Spaces");
        let v_display: CFRetained<CFType> = CFString::from_str("Main").into();
        let v_current: CFRetained<CFType> = unsafe { CFRetained::cast_unchecked(current) };
        let v_spaces: CFRetained<CFType> = unsafe { CFRetained::cast_unchecked(spaces) };
        let facts = CFDictionary::from_slices(
            &[&*k_display, &*k_current, &*k_spaces],
            &[&*v_display, &*v_current, &*v_spaces],
        );

        assert_eq!(
            parse_display_spaces(&facts),
            Some(DisplaySpaces {
                display: "Main".to_owned(),
                current: 20,
                spaces: vec![
                    SpaceEntry { id: 10, user: true },
                    SpaceEntry { id: 20, user: true },
                    SpaceEntry {
                        id: 99,
                        user: false
                    },
                    SpaceEntry { id: 30, user: true },
                ],
            })
        );
    }

    #[test]
    fn managed_display_without_spaces_or_with_non_dict_entries_stays_safe() {
        let k_display = CFString::from_str("Display Identifier");
        let k_current = CFString::from_str("Current Space");
        let k_spaces = CFString::from_str("Spaces");
        let current = entry_dict(7, Some(0));
        let v_current: CFRetained<CFType> = unsafe { CFRetained::cast_unchecked(current) };
        let v_display: CFRetained<CFType> = CFString::from_str("UUID-1").into();
        let no_spaces = CFDictionary::from_slices(&[&*k_display, &*k_current], &[&*v_display, &*v_current]);
        assert_eq!(
            parse_display_spaces(&no_spaces),
            Some(DisplaySpaces {
                display: "UUID-1".to_owned(),
                current: 7,
                spaces: Vec::new(),
            })
        );

        let valid: CFRetained<CFType> = unsafe { CFRetained::cast_unchecked(entry_dict(7, Some(0))) };
        let bogus: CFRetained<CFType> = CFString::from_str("not-a-dict").into();
        let mixed = CFArray::from_retained_objects(&[bogus, valid]);
        let v_spaces: CFRetained<CFType> = unsafe { CFRetained::cast_unchecked(mixed) };
        let with_bogus = CFDictionary::from_slices(
            &[&*k_display, &*k_current, &*k_spaces],
            &[&*v_display, &*v_current, &*v_spaces],
        );
        assert_eq!(
            parse_display_spaces(&with_bogus),
            Some(DisplaySpaces {
                display: "UUID-1".to_owned(),
                current: 7,
                spaces: vec![SpaceEntry { id: 7, user: true }],
            })
        );

        let empty_name: CFRetained<CFType> = CFString::from_str("").into();
        let blank = CFDictionary::from_slices(&[&*k_display, &*k_current], &[&*empty_name, &*v_current]);
        assert_eq!(parse_display_spaces(&blank), None);
    }

    #[test]
    #[ignore = "needs a live macOS session with the user present"]
    fn reads_live_managed_display_spaces_without_crashing() {
        let list = read_display_spaces();
        assert!(!list.is_empty());
        let tracker = Spaces::now();
        assert_eq!(tracker.switched(None), None);
    }
}
