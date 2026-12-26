use std::{
    ffi::{CStr, OsStr, c_char, c_void},
    os::unix::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError},
    time::Duration,
};

use app_system_base::Result;

use crate::fs::watch::Woke;

const UTF8: u32 = 0x0800_0100;
const SINCE_NOW: u64 = u64::MAX;
const LATENCY_SECONDS: f64 = 0.05;
const CREATE_NO_DEFER: u32 = 0x0000_0002;
const CREATE_WATCH_ROOT: u32 = 0x0000_0004;
const CREATE_FILE_EVENTS: u32 = 0x0000_0010;
const EVENT_IDS_WRAPPED: u32 = 0x0000_0008;
const HISTORY_DONE: u32 = 0x0000_0010;
const QUEUE_LABEL: &CStr = c"com.tixxin.fuyu.fs-watch";

type CFTypeRef = *const c_void;
type Callback =
    unsafe extern "C" fn(*mut c_void, *mut c_void, usize, *mut c_void, *const u32, *const u64);

#[repr(C)]
struct StreamContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    copy_description: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFTypeArrayCallBacks: c_void;
    fn CFStringCreateWithBytes(
        alloc: CFTypeRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external: u8,
    ) -> CFTypeRef;
    fn CFArrayCreate(
        allocator: CFTypeRef,
        values: *const CFTypeRef,
        num_values: isize,
        callbacks: *const c_void,
    ) -> CFTypeRef;
    fn CFRelease(value: CFTypeRef);
}

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    fn FSEventStreamCreate(
        allocator: CFTypeRef,
        callback: Callback,
        context: *const StreamContext,
        paths: CFTypeRef,
        since_when: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *mut c_void);
    fn FSEventStreamStart(stream: *mut c_void) -> u8;
    fn FSEventStreamStop(stream: *mut c_void);
    fn FSEventStreamInvalidate(stream: *mut c_void);
    fn FSEventStreamRelease(stream: *mut c_void);
}

unsafe extern "C" {
    fn dispatch_queue_create(label: *const c_char, attr: *const c_void) -> *mut c_void;
    fn dispatch_release(object: *mut c_void);
}

#[derive(Default)]
struct State {
    stopped: bool,
    changed: bool,
}

#[derive(Default)]
struct Signal {
    state: Mutex<State>,
    wake: Condvar,
}

impl Signal {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wake_changed(&self) {
        self.lock().changed = true;
        self.wake.notify_all();
    }
}

struct StreamInfo {
    signal: Arc<Signal>,
    root: PathBuf,
    recursive: bool,
}

#[derive(Clone)]
pub struct Stop(Arc<Signal>);

impl Stop {
    pub fn new() -> Result<Self> {
        Ok(Self(Arc::default()))
    }

    pub fn is_set(&self) -> bool {
        self.0.lock().stopped
    }

    pub fn set(&self) {
        self.0.lock().stopped = true;
        self.0.wake.notify_all();
    }
}

struct Stream {
    stream: *mut c_void,
    queue: *mut c_void,
}

unsafe impl Send for Stream {}

impl Stream {
    fn open(root: &Path, recursive: bool, signal: &Arc<Signal>) -> Option<Self> {
        let real = root.canonicalize().ok().filter(|path| path.is_dir())?;
        let text = real.to_str()?;
        let len = isize::try_from(text.len()).ok()?;
        unsafe {
            let cf_str = CFStringCreateWithBytes(std::ptr::null(), text.as_ptr(), len, UTF8, 0);
            if cf_str.is_null() {
                return None;
            }
            let values = [cf_str];
            let cf_arr = CFArrayCreate(
                std::ptr::null(),
                values.as_ptr(),
                1,
                &raw const kCFTypeArrayCallBacks,
            );
            CFRelease(cf_str);
            if cf_arr.is_null() {
                return None;
            }
            let info = Arc::new(StreamInfo {
                signal: Arc::clone(signal),
                root: real,
                recursive,
            });
            let context = StreamContext {
                version: 0,
                info: Arc::as_ptr(&info).cast_mut().cast(),
                retain: Some(retain_info),
                release: Some(release_info),
                copy_description: None,
            };
            let flags = CREATE_NO_DEFER | CREATE_WATCH_ROOT | CREATE_FILE_EVENTS;
            let stream = FSEventStreamCreate(
                std::ptr::null(),
                on_events,
                &context,
                cf_arr,
                SINCE_NOW,
                LATENCY_SECONDS,
                flags,
            );
            CFRelease(cf_arr);
            if stream.is_null() {
                return None;
            }
            let queue = dispatch_queue_create(QUEUE_LABEL.as_ptr(), std::ptr::null());
            if queue.is_null() {
                FSEventStreamRelease(stream);
                return None;
            }
            FSEventStreamSetDispatchQueue(stream, queue);
            if FSEventStreamStart(stream) == 0 {
                FSEventStreamInvalidate(stream);
                FSEventStreamRelease(stream);
                dispatch_release(queue);
                return None;
            }
            Some(Self { stream, queue })
        }
    }
}

impl Drop for Stream {
    fn drop(&mut self) {
        unsafe {
            FSEventStreamStop(self.stream);
            FSEventStreamInvalidate(self.stream);
            FSEventStreamRelease(self.stream);
            dispatch_release(self.queue);
        }
    }
}

pub struct Ears {
    _stream: Option<Stream>,
    stop: Stop,
}

impl Ears {
    pub fn open(root: &Path, recursive: bool, stop: &Stop) -> Self {
        Self {
            _stream: Stream::open(root, recursive, &stop.0),
            stop: stop.clone(),
        }
    }

    #[cfg(test)]
    pub fn deaf(stop: &Stop) -> Self {
        Self {
            _stream: None,
            stop: stop.clone(),
        }
    }

    pub fn stopped_within(&self, pause: Duration) -> bool {
        let held = self.stop.0.lock();
        let (mut held, _) = self
            .stop
            .0
            .wake
            .wait_timeout_while(held, pause, |state| !state.stopped)
            .unwrap_or_else(PoisonError::into_inner);
        if held.stopped {
            return true;
        }
        held.changed = false;
        false
    }

    pub fn wait(&mut self, timeout: Duration) -> Woke {
        let mut state = self.stop.0.lock();
        if state.stopped {
            return Woke::Stopped;
        }
        if state.changed {
            state.changed = false;
            return Woke::Changed;
        }
        let (mut state, _) = self
            .stop
            .0
            .wake
            .wait_timeout_while(state, timeout, |state| !state.stopped && !state.changed)
            .unwrap_or_else(PoisonError::into_inner);
        if state.stopped {
            Woke::Stopped
        } else if state.changed {
            state.changed = false;
            Woke::Changed
        } else {
            Woke::Quiet
        }
    }
}

unsafe extern "C" fn retain_info(info: *const c_void) -> *const c_void {
    unsafe { Arc::increment_strong_count(info.cast::<StreamInfo>()) };
    info
}

unsafe extern "C" fn release_info(info: *const c_void) {
    unsafe { Arc::decrement_strong_count(info.cast::<StreamInfo>()) };
}

unsafe extern "C" fn on_events(
    _: *mut c_void,
    info: *mut c_void,
    count: usize,
    paths: *mut c_void,
    flags: *const u32,
    _: *const u64,
) {
    if info.is_null() || paths.is_null() || flags.is_null() || count == 0 {
        return;
    }
    let info = unsafe { &*info.cast::<StreamInfo>() };
    let paths = unsafe { std::slice::from_raw_parts(paths.cast::<*const c_char>(), count) };
    let flags = unsafe { std::slice::from_raw_parts(flags, count) };
    let wakes = paths.iter().zip(flags).any(|(path, flags)| {
        let path = OsStr::from_bytes(unsafe { CStr::from_ptr(*path) }.to_bytes());
        path_wakes(&info.root, info.recursive, Path::new(path), *flags)
    });
    if wakes {
        info.signal.wake_changed();
    }
}

fn event_wakes(flags: u32) -> bool {
    flags == 0 || flags & !(HISTORY_DONE | EVENT_IDS_WRAPPED) != 0
}

fn path_wakes(root: &Path, recursive: bool, path: &Path, flags: u32) -> bool {
    let is_near = |below: &Path| below.components().count() <= 1;
    event_wakes(flags) && (recursive || path.strip_prefix(root).map_or(true, is_near))
}

#[cfg(test)]
mod tests {
    use super::*;
    use app_system_base::test_dir::TestDir;
    use std::{fs, time::Instant};

    #[test]
    fn event_flags_wake_on_file_and_content_changes() {
        assert!(event_wakes(0));
        assert!(event_wakes(0x0000_0001));
        assert!(event_wakes(0x0000_0020));
        assert!(event_wakes(0x0000_0100));
        assert!(event_wakes(0x0000_0200));
        assert!(event_wakes(0x0000_0800));
        assert!(event_wakes(0x0000_1000));
        assert!(!event_wakes(HISTORY_DONE));
        assert!(!event_wakes(EVENT_IDS_WRAPPED));
        assert!(!event_wakes(HISTORY_DONE | EVENT_IDS_WRAPPED));
    }

    #[test]
    fn without_subfolders_only_what_lies_right_in_the_folder_wakes() {
        const WRITTEN: u32 = 0x0000_1000;
        let root = Path::new("/private/tmp/watched");
        let wakes = |recursive, path: &str| path_wakes(root, recursive, Path::new(path), WRITTEN);
        for path in [
            "/private/tmp/watched",
            "/private/tmp/watched/a.txt",
            "/private/tmp/watched/sub/",
            "/private/tmp",
            "/elsewhere/a.txt",
        ] {
            assert!(wakes(false, path) && wakes(true, path), "{path}");
        }
        let deep = "/private/tmp/watched/sub/deep.txt";
        assert!(!wakes(false, deep) && wakes(true, deep));
        assert!(!path_wakes(root, false, root, HISTORY_DONE));
    }

    #[test]
    fn fsevents_wakes_before_sweep_timeout_on_content_change() {
        let dir = TestDir::new("fs-mac-ears");
        let file = dir.join("note.txt");
        fs::write(&file, b"one").unwrap();
        let stop = Stop::new().unwrap();
        let mut ears = Ears::open(dir.path(), false, &stop);
        assert!(ears._stream.is_some());
        let started = Instant::now();
        let target = file.clone();
        let writer = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(80));
            fs::write(target, b"two").unwrap();
        });
        let woke = ears.wait(Duration::from_secs(5));
        writer.join().unwrap();
        assert!(matches!(woke, Woke::Changed));
        assert!(started.elapsed() < Duration::from_secs(3));
        stop.set();
        assert!(matches!(ears.wait(Duration::from_secs(5)), Woke::Stopped));
    }

    #[test]
    fn non_recursive_ears_ignore_deep_subfolder_changes_and_wake_on_direct_or_root_changes() {
        let dir = TestDir::new("fs-mac-ears-shallow");
        let watched = dir.join("watched");
        let nested = watched.join("sub").join("nested");
        fs::create_dir_all(&nested).unwrap();
        let deep = watched.join("sub").join("deep.txt");
        fs::write(&deep, b"v1").unwrap();
        std::thread::sleep(Duration::from_millis(150));

        let stop = Stop::new().unwrap();
        let mut ears = Ears::open(&watched, false, &stop);
        assert!(ears._stream.is_some());

        fs::write(&deep, b"v2").unwrap();
        fs::write(nested.join("leaf.txt"), b"leaf").unwrap();
        assert!(matches!(ears.wait(Duration::from_millis(350)), Woke::Quiet));

        fs::write(watched.join("direct.txt"), b"top").unwrap();
        assert!(matches!(ears.wait(Duration::from_secs(5)), Woke::Changed));

        let recursive_stop = Stop::new().unwrap();
        let mut recursive_ears = Ears::open(&watched, true, &recursive_stop);
        fs::write(nested.join("leaf.txt"), b"leaf2").unwrap();
        assert!(matches!(recursive_ears.wait(Duration::from_secs(5)), Woke::Changed));
        recursive_stop.set();

        fs::rename(&watched, dir.join("moved")).unwrap();
        assert!(matches!(ears.wait(Duration::from_secs(5)), Woke::Changed));

        stop.set();
        assert!(matches!(ears.wait(Duration::from_secs(5)), Woke::Stopped));
    }

    #[test]
    fn a_folder_opened_by_the_name_of_its_volume_wakes_too() {
        let dir = TestDir::new("fs-mac-ears-volume");
        let real = dir.path().canonicalize().unwrap();
        let through = Path::new("/System/Volumes/Data").join(real.strip_prefix("/").unwrap());
        std::thread::sleep(Duration::from_millis(150));
        let stop = Stop::new().unwrap();
        let mut ears = Ears::open(&through, false, &stop);
        assert!(ears._stream.is_some());
        fs::write(through.join("direct.txt"), b"top").unwrap();
        assert!(matches!(ears.wait(Duration::from_secs(5)), Woke::Changed));
    }
}
