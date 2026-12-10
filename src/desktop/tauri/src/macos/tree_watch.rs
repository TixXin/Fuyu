use std::{
    ffi::c_void,
    path::Path,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc,
    },
};

use dispatch2::{DispatchQueue, DispatchRetained};
use objc2_core_foundation::{CFArray, CFString};

const SINCE_NOW: u64 = u64::MAX;
const LATENCY_SECONDS: f64 = 0.1;
const CREATE_NO_DEFER: u32 = 0x02;
const CREATE_WATCH_ROOT: u32 = 0x04;
const CREATE_FILE_EVENTS: u32 = 0x10;
const MUST_SCAN_SUB_DIRS: u32 = 0x01;
const USER_DROPPED: u32 = 0x02;
const KERNEL_DROPPED: u32 = 0x04;
const ROOT_CHANGED: u32 = 0x20;
const ITEM_CREATED: u32 = 0x100;
const ITEM_REMOVED: u32 = 0x200;
const ITEM_RENAMED: u32 = 0x800;
const CHANGED: u8 = 1;
const BROKEN: u8 = 2;

type Callback = extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *const u32, *const u64);

#[repr(C)]
struct StreamContext {
    version: isize,
    info: *mut c_void,
    retain: Option<extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<extern "C" fn(*const c_void)>,
    copy_description: Option<extern "C" fn(*const c_void) -> *const c_void>,
}

#[link(name = "CoreServices", kind = "framework")]
extern "C" {
    fn FSEventStreamCreate(
        allocator: *const c_void,
        callback: Callback,
        context: *const StreamContext,
        paths: &CFArray<CFString>,
        since_when: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: &DispatchQueue);
    fn FSEventStreamStart(stream: *mut c_void) -> u8;
    fn FSEventStreamStop(stream: *mut c_void);
    fn FSEventStreamInvalidate(stream: *mut c_void);
    fn FSEventStreamRelease(stream: *mut c_void);
}

pub(crate) struct TreeWatch {
    stream: *mut c_void,
    state: Arc<AtomicU8>,
    _queue: DispatchRetained<DispatchQueue>,
}

unsafe impl Send for TreeWatch {}

impl TreeWatch {
    pub(crate) fn new(root: &Path) -> Option<Self> {
        let root = root.canonicalize().ok().filter(|root| root.is_dir())?;
        let path = CFString::from_str(root.to_str()?);
        let paths = CFArray::from_retained_objects(&[path]);
        let state = Arc::new(AtomicU8::new(0));
        let context = StreamContext {
            version: 0,
            info: Arc::as_ptr(&state).cast_mut().cast(),
            retain: Some(retain_state),
            release: Some(release_state),
            copy_description: None,
        };
        let flags = CREATE_NO_DEFER | CREATE_WATCH_ROOT | CREATE_FILE_EVENTS;
        let stream = unsafe { FSEventStreamCreate(std::ptr::null(), on_events, &context, &paths, SINCE_NOW, LATENCY_SECONDS, flags) };
        if stream.is_null() {
            return None;
        }
        let queue = DispatchQueue::new("com.tixxin.fuyu.tree-watch", None);
        unsafe { FSEventStreamSetDispatchQueue(stream, &queue) };
        let watch = Self { stream, state, _queue: queue };
        (unsafe { FSEventStreamStart(stream) } != 0).then_some(watch)
    }

    pub(crate) fn take_changed(&mut self) -> Option<bool> {
        let state = self.state.swap(0, Ordering::AcqRel);
        if state & BROKEN != 0 {
            self.state.store(BROKEN, Ordering::Release);
            return None;
        }
        Some(state & CHANGED != 0)
    }
}

impl Drop for TreeWatch {
    fn drop(&mut self) {
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
        }
    }
}

extern "C" fn retain_state(info: *const c_void) -> *const c_void {
    unsafe { Arc::increment_strong_count(info.cast::<AtomicU8>()) };
    info
}

extern "C" fn release_state(info: *const c_void) {
    unsafe { Arc::decrement_strong_count(info.cast::<AtomicU8>()) };
}

extern "C" fn on_events(_stream: *mut c_void, info: *mut c_void, count: usize, _paths: *mut c_void, flags: *const u32, _ids: *const u64) {
    if info.is_null() || flags.is_null() {
        return;
    }
    let state = unsafe { &*info.cast::<AtomicU8>() };
    let flags = unsafe { std::slice::from_raw_parts(flags, count) };
    let found = flags.iter().fold(0, |found, flag| found | event_state(*flag));
    if found != 0 {
        state.fetch_or(found, Ordering::AcqRel);
    }
}

fn event_state(flags: u32) -> u8 {
    if flags & ROOT_CHANGED != 0 {
        BROKEN
    } else if flags & (MUST_SCAN_SUB_DIRS | USER_DROPPED | KERNEL_DROPPED | ITEM_CREATED | ITEM_REMOVED | ITEM_RENAMED) != 0 {
        CHANGED
    } else {
        0
    }
}
