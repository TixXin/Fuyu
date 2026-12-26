use std::{ffi::c_void, ptr, sync::Arc};

use objc2::{MainThreadMarker, rc::Retained};
use objc2_foundation::NSString;

type OnChange = Arc<dyn Fn() + Send + Sync>;

const DELIVER_IMMEDIATELY: isize = 4;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFNotificationCenterGetDistributedCenter() -> *const c_void;
    fn CFNotificationCenterAddObserver(
        center: *const c_void,
        observer: *const c_void,
        callback: extern "C" fn(
            *const c_void,
            *mut c_void,
            *const c_void,
            *const c_void,
            *const c_void,
        ),
        name: *const c_void,
        object: *const c_void,
        suspension_behavior: isize,
    );
    fn CFNotificationCenterRemoveEveryObserver(center: *const c_void, observer: *const c_void);
}

extern "C" fn heard(
    _: *const c_void,
    observer: *mut c_void,
    _: *const c_void,
    _: *const c_void,
    _: *const c_void,
) {
    let on_change = unsafe { &*observer.cast::<OnChange>() };
    on_change();
}

pub struct Notice {
    observer: *mut OnChange,
}

unsafe impl Send for Notice {}

impl Notice {
    pub fn watch(name: &str, on_change: OnChange) -> Self {
        let observer = Box::into_raw(Box::new(on_change));
        let name = NSString::from_str(name);
        unsafe {
            CFNotificationCenterAddObserver(
                CFNotificationCenterGetDistributedCenter(),
                observer.cast(),
                heard,
                Retained::as_ptr(&name).cast(),
                ptr::null(),
                DELIVER_IMMEDIATELY,
            );
        }
        Self { observer }
    }
}

impl Drop for Notice {
    fn drop(&mut self) {
        unsafe {
            CFNotificationCenterRemoveEveryObserver(
                CFNotificationCenterGetDistributedCenter(),
                self.observer.cast(),
            );
            if MainThreadMarker::new().is_some() {
                drop(Box::from_raw(self.observer));
            }
        }
    }
}
