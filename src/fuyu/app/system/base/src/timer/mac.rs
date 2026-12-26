use std::{
    ffi::{CStr, c_char, c_int, c_void},
    sync::{Arc, mpsc},
    thread,
};

use super::Inner;
use crate::subscription::Subscription;

const CAN_SLEEP: u32 = 0xE000_0270;
const WILL_SLEEP: u32 = 0xE000_0280;
const HAS_POWERED_ON: u32 = 0xE000_0300;
const NOTIFY_REUSE: c_int = 1;
const READ_CALLBACK: usize = 1;

const SYSTEM_NOTIFICATIONS: [&CStr; 2] = [
    c"com.apple.system.timezone",
    c"com.apple.system.clock_set",
];

type CFTypeRef = *const c_void;
type InterestCallback = unsafe extern "C" fn(*mut c_void, u32, u32, *mut c_void);
type FdCallback = unsafe extern "C" fn(CFTypeRef, usize, *mut c_void);
type Poke = Arc<dyn Fn() + Send + Sync>;

#[repr(C)]
struct RunLoopSourceContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    copy_description: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    equal: Option<unsafe extern "C" fn(*const c_void, *const c_void) -> u8>,
    hash: Option<unsafe extern "C" fn(*const c_void) -> usize>,
    schedule: Option<unsafe extern "C" fn(*mut c_void, CFTypeRef, CFTypeRef)>,
    cancel: Option<unsafe extern "C" fn(*mut c_void, CFTypeRef, CFTypeRef)>,
    perform: Option<unsafe extern "C" fn(*mut c_void)>,
}

#[repr(C)]
struct FileDescriptorContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    copy_description: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: CFTypeRef;
    fn CFRetain(value: CFTypeRef) -> CFTypeRef;
    fn CFRelease(value: CFTypeRef);
    fn CFRunLoopGetCurrent() -> CFTypeRef;
    fn CFRunLoopAddSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFTypeRef);
    fn CFRunLoopRemoveSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFTypeRef);
    fn CFRunLoopRun();
    fn CFRunLoopStop(run_loop: CFTypeRef);
    fn CFRunLoopWakeUp(run_loop: CFTypeRef);
    fn CFRunLoopSourceCreate(
        allocator: CFTypeRef,
        order: isize,
        context: *mut RunLoopSourceContext,
    ) -> CFTypeRef;
    fn CFRunLoopSourceSignal(source: CFTypeRef);
    fn CFFileDescriptorCreate(
        allocator: CFTypeRef,
        fd: c_int,
        close_on_invalidate: u8,
        callout: FdCallback,
        context: *const FileDescriptorContext,
    ) -> CFTypeRef;
    fn CFFileDescriptorGetNativeDescriptor(fd: CFTypeRef) -> c_int;
    fn CFFileDescriptorEnableCallBacks(fd: CFTypeRef, types: usize);
    fn CFFileDescriptorInvalidate(fd: CFTypeRef);
    fn CFFileDescriptorCreateRunLoopSource(
        allocator: CFTypeRef,
        fd: CFTypeRef,
        order: isize,
    ) -> CFTypeRef;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IORegisterForSystemPower(
        refcon: *mut c_void,
        port: *mut *mut c_void,
        callback: InterestCallback,
        notifier: *mut u32,
    ) -> u32;
    fn IODeregisterForSystemPower(notifier: *mut u32) -> i32;
    fn IONotificationPortGetRunLoopSource(port: *mut c_void) -> CFTypeRef;
    fn IONotificationPortDestroy(port: *mut c_void);
    fn IOAllowPowerChange(connection: u32, notification: isize) -> i32;
    fn IOServiceClose(connection: u32) -> i32;
}

unsafe extern "C" {
    fn notify_register_file_descriptor(
        name: *const c_char,
        notify_fd: *mut c_int,
        flags: c_int,
        out_token: *mut c_int,
    ) -> u32;
    fn notify_cancel(token: c_int) -> u32;
}

struct Listener {
    connection: u32,
    poke: Poke,
}

struct StopHandle {
    run_loop: CFTypeRef,
    stop_source: CFTypeRef,
}

unsafe impl Send for StopHandle {}

impl StopHandle {
    fn stop(self, join: thread::JoinHandle<()>) {
        unsafe {
            CFRunLoopSourceSignal(self.stop_source);
            CFRunLoopWakeUp(self.run_loop);
        }
        let _ = join.join();
        unsafe {
            CFRelease(self.stop_source);
            CFRelease(self.run_loop);
        }
    }
}

pub(super) fn watch(inner: &Arc<Inner>) -> Vec<Subscription> {
    let weak = Arc::downgrade(inner);
    let poke: Poke = Arc::new(move || {
        if let Some(inner) = weak.upgrade() {
            inner.poke();
        }
    });
    watch_with(poke, &SYSTEM_NOTIFICATIONS).into_iter().collect()
}

fn watch_with(poke: Poke, names: &[&CStr]) -> Option<Subscription> {
    let owned_names: Vec<std::ffi::CString> = names.iter().map(|name| (*name).to_owned()).collect();
    let (started, ready) = mpsc::channel();
    let join = thread::Builder::new()
        .name("fuyu-timer-watch".into())
        .spawn(move || serve(poke, &owned_names, &started))
        .ok()?;
    let handle = ready.recv().ok().flatten()?;
    Some(Subscription::new(move || handle.stop(join)))
}

fn serve(poke: Poke, names: &[std::ffi::CString], started: &mpsc::Sender<Option<StopHandle>>) {
    let listener = Box::into_raw(Box::new(Listener {
        connection: 0,
        poke,
    }));
    let mut port = std::ptr::null_mut();
    let mut notifier = 0u32;
    let connection = unsafe {
        IORegisterForSystemPower(listener.cast(), &mut port, power_changed, &mut notifier)
    };
    if connection == 0 {
        let _ = started.send(None);
        drop(unsafe { Box::from_raw(listener) });
        return;
    }
    unsafe {
        (*listener).connection = connection;
        let run_loop = CFRunLoopGetCurrent();
        let mut stop_context = RunLoopSourceContext {
            version: 0,
            info: std::ptr::null_mut(),
            retain: None,
            release: None,
            copy_description: None,
            equal: None,
            hash: None,
            schedule: None,
            cancel: None,
            perform: Some(stop_run_loop),
        };
        let stop_source = CFRunLoopSourceCreate(std::ptr::null(), 0, &mut stop_context);
        if stop_source.is_null() {
            IODeregisterForSystemPower(&mut notifier);
            IOServiceClose(connection);
            IONotificationPortDestroy(port);
            let _ = started.send(None);
            drop(Box::from_raw(listener));
            return;
        }
        CFRunLoopAddSource(run_loop, stop_source, kCFRunLoopCommonModes);
        CFRunLoopAddSource(
            run_loop,
            IONotificationPortGetRunLoopSource(port),
            kCFRunLoopCommonModes,
        );
        let (tokens, cf_fd, fd_source) = attach_darwin(run_loop, names, listener.cast());
        let handle = StopHandle {
            run_loop: CFRetain(run_loop),
            stop_source: CFRetain(stop_source),
        };
        let _ = started.send(Some(handle));
        CFRunLoopRun();
        if !fd_source.is_null() {
            CFRunLoopRemoveSource(run_loop, fd_source, kCFRunLoopCommonModes);
            CFRelease(fd_source);
        }
        if !cf_fd.is_null() {
            CFFileDescriptorInvalidate(cf_fd);
            CFRelease(cf_fd);
        }
        for token in tokens {
            notify_cancel(token);
        }
        CFRunLoopRemoveSource(run_loop, stop_source, kCFRunLoopCommonModes);
        CFRelease(stop_source);
        IODeregisterForSystemPower(&mut notifier);
        IOServiceClose(connection);
        IONotificationPortDestroy(port);
        drop(Box::from_raw(listener));
    }
}

unsafe fn attach_darwin(
    run_loop: CFTypeRef,
    names: &[std::ffi::CString],
    info: *mut c_void,
) -> (Vec<c_int>, CFTypeRef, CFTypeRef) {
    let mut fd: c_int = -1;
    let mut tokens = Vec::new();
    for name in names {
        let flags = if tokens.is_empty() { 0 } else { NOTIFY_REUSE };
        let mut token: c_int = 0;
        let status =
            unsafe { notify_register_file_descriptor(name.as_ptr(), &mut fd, flags, &mut token) };
        if status == 0 {
            tokens.push(token);
        }
    }
    if tokens.is_empty() || fd < 0 {
        return (tokens, std::ptr::null(), std::ptr::null());
    }
    let flags = unsafe { libc::fcntl(fd, libc::F_GETFL) };
    if flags >= 0 {
        let _ = unsafe { libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) };
    }
    let context = FileDescriptorContext {
        version: 0,
        info,
        retain: None,
        release: None,
        copy_description: None,
    };
    let cf_fd =
        unsafe { CFFileDescriptorCreate(std::ptr::null(), fd, 0, notify_fired, &context) };
    if cf_fd.is_null() {
        return (tokens, std::ptr::null(), std::ptr::null());
    }
    let fd_source = unsafe { CFFileDescriptorCreateRunLoopSource(std::ptr::null(), cf_fd, 0) };
    if fd_source.is_null() {
        unsafe {
            CFFileDescriptorInvalidate(cf_fd);
            CFRelease(cf_fd);
        }
        return (tokens, std::ptr::null(), std::ptr::null());
    }
    unsafe {
        CFRunLoopAddSource(run_loop, fd_source, kCFRunLoopCommonModes);
        CFFileDescriptorEnableCallBacks(cf_fd, READ_CALLBACK);
    }
    (tokens, cf_fd, fd_source)
}

unsafe extern "C" fn stop_run_loop(_: *mut c_void) {
    unsafe { CFRunLoopStop(CFRunLoopGetCurrent()) };
}

unsafe extern "C" fn power_changed(
    refcon: *mut c_void,
    _: u32,
    message: u32,
    argument: *mut c_void,
) {
    let Some(listener) = (unsafe { (refcon as *const Listener).as_ref() }) else {
        return;
    };
    if message == HAS_POWERED_ON {
        (listener.poke)();
    }
    if message == WILL_SLEEP || message == CAN_SLEEP {
        unsafe { IOAllowPowerChange(listener.connection, argument as isize) };
    }
}

unsafe extern "C" fn notify_fired(fd_ref: CFTypeRef, _: usize, info: *mut c_void) {
    let fd = unsafe { CFFileDescriptorGetNativeDescriptor(fd_ref) };
    let mut buf = [0u8; 64];
    loop {
        let read = unsafe { libc::read(fd, buf.as_mut_ptr().cast(), buf.len()) };
        if read <= 0 {
            break;
        }
    }
    unsafe { CFFileDescriptorEnableCallBacks(fd_ref, READ_CALLBACK) };
    if let Some(listener) = unsafe { (info as *const Listener).as_ref() } {
        (listener.poke)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{ffi::CString, time::Duration};

    unsafe extern "C" {
        fn notify_post(name: *const c_char) -> u32;
    }

    #[test]
    fn watcher_stops_cleanly_and_wakes_on_darwin_notification() {
        let name = CString::new(format!("com.tixxin.fuyu.test.timer.{}", std::process::id()))
            .expect("name");
        let (send, recv) = mpsc::channel();
        let subscription = watch_with(
            Arc::new(move || {
                let _ = send.send(());
            }),
            &[name.as_c_str()],
        )
        .expect("mac watcher started");
        assert_eq!(unsafe { notify_post(name.as_ptr()) }, 0);
        recv.recv_timeout(Duration::from_secs(5))
            .expect("poked by darwin notification");
        drop(subscription);
    }

    #[test]
    fn immediate_drop_never_hangs() {
        for _ in 0..5 {
            let subscription = watch_with(Arc::new(|| {}), &[]).expect("started");
            drop(subscription);
        }
    }
}
