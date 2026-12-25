use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use app_system_base::{Error, Result, poll::Poller, subscription::Subscription};

use super::{Change, Report, Session, Wakefulness};

const LOCK_POLL: Duration = Duration::from_secs(1);
const UTF8: u32 = 0x0800_0100;
const CAN_SLEEP: u32 = 0xE000_0270;
const WILL_SLEEP: u32 = 0xE000_0280;
const HAS_POWERED_ON: u32 = 0xE000_0300;
const ASSERTION_ON: u32 = 255;
const ON_BATTERY: &CStr = c"Battery Power";
const POWER_SOURCE_NOTIFY: &CStr = c"com.apple.system.powersources.source";

type CFTypeRef = *const c_void;
type InterestCallback = unsafe extern "C" fn(*mut c_void, u32, u32, *mut c_void);
type MachPortCallback = unsafe extern "C" fn(CFTypeRef, *mut c_void, isize, *mut c_void);

#[repr(C)]
struct MachPortContext {
    version: isize,
    info: *mut c_void,
    retain: Option<unsafe extern "C" fn(*const c_void) -> *const c_void>,
    release: Option<unsafe extern "C" fn(*const c_void)>,
    copy_description: Option<unsafe extern "C" fn(*const c_void) -> CFTypeRef>,
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: CFTypeRef;
    fn CFStringCreateWithCString(
        allocator: CFTypeRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFTypeRef;
    fn CFDictionaryGetValue(dictionary: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFGetTypeID(value: CFTypeRef) -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFBooleanGetValue(value: CFTypeRef) -> u8;
    fn CFEqual(one: CFTypeRef, other: CFTypeRef) -> u8;
    fn CFRetain(value: CFTypeRef) -> CFTypeRef;
    fn CFRelease(value: CFTypeRef);
    fn CFRunLoopGetCurrent() -> CFTypeRef;
    fn CFRunLoopAddSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFTypeRef);
    fn CFRunLoopRemoveSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFTypeRef);
    fn CFRunLoopSourceInvalidate(source: CFTypeRef);
    fn CFRunLoopRun();
    fn CFRunLoopStop(run_loop: CFTypeRef);
    fn CFRunLoopWakeUp(run_loop: CFTypeRef);
    fn CFMachPortCreateWithPort(
        allocator: CFTypeRef,
        port: u32,
        callout: MachPortCallback,
        context: *mut MachPortContext,
        should_free_info: *mut u8,
    ) -> CFTypeRef;
    fn CFMachPortCreateRunLoopSource(
        allocator: CFTypeRef,
        port: CFTypeRef,
        order: isize,
    ) -> CFTypeRef;
    fn CFMachPortInvalidate(port: CFTypeRef);
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGSessionCopyCurrentDictionary() -> CFTypeRef;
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
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSGetProvidingPowerSourceType(snapshot: CFTypeRef) -> CFTypeRef;
    fn IOPMAssertionCreateWithName(
        kind: CFTypeRef,
        level: u32,
        name: CFTypeRef,
        assertion: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(assertion: u32) -> i32;
}

unsafe extern "C" {
    fn notify_register_mach_port(
        name: *const c_char,
        port: *mut u32,
        flags: i32,
        token: *mut i32,
    ) -> u32;
    fn notify_cancel(token: i32) -> u32;
}

struct Text(CFTypeRef);

impl Text {
    fn new(text: &CStr) -> Self {
        Self(unsafe { CFStringCreateWithCString(std::ptr::null(), text.as_ptr(), UTF8) })
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn assertion_type(display: bool) -> &'static CStr {
    if display {
        c"PreventUserIdleDisplaySleep"
    } else {
        c"PreventUserIdleSystemSleep"
    }
}

fn power_message(message: u32) -> (Option<Change>, bool) {
    match message {
        CAN_SLEEP => (None, true),
        WILL_SLEEP => (Some(Change::Sleep), true),
        HAS_POWERED_ON => (Some(Change::Wake), false),
        _ => (None, false),
    }
}

pub struct Requests;

impl Wakefulness for Requests {
    fn keep(&self, display: bool, reason: &str) -> Result<Subscription> {
        let kind = Text::new(assertion_type(display));
        let name = CString::new(reason).map_err(|error| Error::invalid(error.to_string()))?;
        let name = Text::new(&name);
        if kind.0.is_null() || name.0.is_null() {
            return Err(Error::failed("macOS could not read the reason"));
        }
        let mut assertion = 0u32;
        let status =
            unsafe { IOPMAssertionCreateWithName(kind.0, ASSERTION_ON, name.0, &mut assertion) };
        if status != 0 {
            return Err(Error::failed(format!(
                "macOS refused to stay awake: {status:#x}"
            )));
        }
        Ok(Subscription::new(move || {
            unsafe { IOPMAssertionRelease(assertion) };
        }))
    }
}

fn uses_battery() -> bool {
    let battery = Text::new(ON_BATTERY);
    unsafe {
        let snapshot = IOPSCopyPowerSourcesInfo();
        if snapshot.is_null() {
            return false;
        }
        let now = IOPSGetProvidingPowerSourceType(snapshot);
        let same = !now.is_null() && !battery.0.is_null() && CFEqual(now, battery.0) != 0;
        CFRelease(snapshot);
        same
    }
}

pub(super) fn session_locked() -> bool {
    const KEY: &CStr = c"CGSSessionScreenIsLocked";
    let key = Text::new(KEY);
    if key.0.is_null() {
        return false;
    }
    unsafe {
        let session = CGSessionCopyCurrentDictionary();
        if session.is_null() {
            return false;
        }
        let value = CFDictionaryGetValue(session, key.0);
        let locked = !value.is_null()
            && CFGetTypeID(value) == CFBooleanGetTypeID()
            && CFBooleanGetValue(value) != 0;
        CFRelease(session);
        locked
    }
}

struct Listener {
    connection: u32,
    report: Arc<Report>,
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
    let (change, allow) = power_message(message);
    if let Some(change) = change {
        (listener.report)(change);
    }
    if allow {
        unsafe { IOAllowPowerChange(listener.connection, argument as isize) };
    }
}

unsafe extern "C" fn source_changed(
    _: CFTypeRef,
    _: *mut c_void,
    _: isize,
    context: *mut c_void,
) {
    if let Some(listener) = unsafe { (context as *const Listener).as_ref() } {
        (listener.report)(Change::Source);
    }
}

struct SourceWatch {
    token: i32,
    port: CFTypeRef,
    source: CFTypeRef,
}

impl SourceWatch {
    fn start(name: &CStr, listener: *mut c_void, run_loop: CFTypeRef) -> Option<Self> {
        let mut mach_port = 0u32;
        let mut token = 0i32;
        let status =
            unsafe { notify_register_mach_port(name.as_ptr(), &mut mach_port, 0, &mut token) };
        if status != 0 || mach_port == 0 {
            return None;
        }
        let mut context = MachPortContext {
            version: 0,
            info: listener,
            retain: None,
            release: None,
            copy_description: None,
        };
        let mut should_free = 0u8;
        let port = unsafe {
            CFMachPortCreateWithPort(
                std::ptr::null(),
                mach_port,
                source_changed,
                &mut context,
                &mut should_free,
            )
        };
        if port.is_null() {
            unsafe { notify_cancel(token) };
            return None;
        }
        let source = unsafe { CFMachPortCreateRunLoopSource(std::ptr::null(), port, 0) };
        if source.is_null() {
            unsafe {
                CFMachPortInvalidate(port);
                CFRelease(port);
                notify_cancel(token);
            }
            return None;
        }
        unsafe { CFRunLoopAddSource(run_loop, source, kCFRunLoopCommonModes) };
        Some(Self {
            token,
            port,
            source,
        })
    }

    fn stop(self, run_loop: CFTypeRef) {
        unsafe {
            CFRunLoopRemoveSource(run_loop, self.source, kCFRunLoopCommonModes);
            CFRunLoopSourceInvalidate(self.source);
            CFRelease(self.source);
            CFMachPortInvalidate(self.port);
            CFRelease(self.port);
            notify_cancel(self.token);
        }
    }
}

struct RunLoop(CFTypeRef);

unsafe impl Send for RunLoop {}

impl Drop for RunLoop {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn serve(
    notify_name: &CStr,
    report: Arc<Report>,
    stop: Arc<AtomicBool>,
    started: &mpsc::Sender<Option<RunLoop>>,
) {
    let listener = Box::into_raw(Box::new(Listener {
        connection: 0,
        report,
    }));
    let mut port = std::ptr::null_mut();
    let mut notifier = 0u32;
    let connection = unsafe {
        IORegisterForSystemPower(listener.cast(), &mut port, power_changed, &mut notifier)
    };
    if connection == 0 || port.is_null() {
        if connection != 0 {
            unsafe {
                IODeregisterForSystemPower(&mut notifier);
                IOServiceClose(connection);
            }
        }
        if !port.is_null() {
            unsafe { IONotificationPortDestroy(port) };
        }
        let _ = started.send(None);
    } else {
        unsafe {
            (*listener).connection = connection;
            let run_loop = CFRunLoopGetCurrent();
            let power_source = IONotificationPortGetRunLoopSource(port);
            if !power_source.is_null() {
                CFRunLoopAddSource(run_loop, power_source, kCFRunLoopCommonModes);
            }
            let charger = SourceWatch::start(notify_name, listener.cast(), run_loop);
            let retained = RunLoop(CFRetain(run_loop));
            let _ = started.send(Some(retained));
            if !stop.load(Ordering::SeqCst) {
                CFRunLoopRun();
            }
            if let Some(charger) = charger {
                charger.stop(run_loop);
            }
            if !power_source.is_null() {
                CFRunLoopRemoveSource(run_loop, power_source, kCFRunLoopCommonModes);
            }
            IODeregisterForSystemPower(&mut notifier);
            IOServiceClose(connection);
            IONotificationPortDestroy(port);
        }
    }
    drop(unsafe { Box::from_raw(listener) });
}

fn watch_with_notify(
    poller: &Poller,
    notify_name: CString,
    report: Report,
) -> Result<Subscription> {
    let report = Arc::new(report);
    let stop = Arc::new(AtomicBool::new(false));
    let (started, ready) = mpsc::channel();
    let (theirs, theirs_stop) = (Arc::clone(&report), Arc::clone(&stop));
    let thread = thread::Builder::new()
        .name("fuyu-sleep-watch".into())
        .spawn(move || serve(&notify_name, theirs, theirs_stop, &started))
        .map_err(|error| Error::failed(error.to_string()))?;
    let Some(run_loop) = ready.recv().ok().flatten() else {
        let _ = thread.join();
        return Err(Error::failed("cannot listen for sleep and wake"));
    };
    let mut locked = session_locked();
    let locks = poller.add(LOCK_POLL, move || {
        let now = session_locked();
        if std::mem::replace(&mut locked, now) != now {
            report(if now { Change::Lock } else { Change::Unlock });
        }
        Some(LOCK_POLL)
    });
    Ok(Subscription::new(move || {
        drop(locks);
        stop.store(true, Ordering::SeqCst);
        if thread.thread().id() == thread::current().id() {
            unsafe {
                CFRunLoopStop(run_loop.0);
                CFRunLoopWakeUp(run_loop.0);
            }
            return;
        }
        while !thread.is_finished() {
            unsafe {
                CFRunLoopStop(run_loop.0);
                CFRunLoopWakeUp(run_loop.0);
            }
            thread::sleep(Duration::from_millis(1));
        }
        let _ = thread.join();
        drop(run_loop);
    }))
}

pub struct System {
    pub poller: Poller,
}

impl Session for System {
    fn is_locked(&self) -> Result<bool> {
        Ok(session_locked())
    }

    fn on_battery(&self) -> Result<bool> {
        Ok(uses_battery())
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        watch_with_notify(&self.poller, POWER_SOURCE_NOTIFY.to_owned(), report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn assertion_types_and_power_messages_map_as_expected() {
        assert_eq!(assertion_type(false), c"PreventUserIdleSystemSleep");
        assert_eq!(assertion_type(true), c"PreventUserIdleDisplaySleep");
        assert_eq!(power_message(CAN_SLEEP), (None, true));
        assert_eq!(power_message(WILL_SLEEP), (Some(Change::Sleep), true));
        assert_eq!(power_message(HAS_POWERED_ON), (Some(Change::Wake), false));
        assert_eq!(power_message(0), (None, false));
    }

    #[test]
    fn keeping_awake_rejects_a_reason_with_a_nul_byte() {
        let Err(error) = Requests.keep(false, "a\0b") else {
            panic!("expected invalid");
        };
        assert_eq!(error.code, app_system_base::Code::Invalid);
    }

    fn receive_port_count() -> usize {
        const RECEIVE: u32 = 1 << 17;
        unsafe extern "C" {
            static mach_task_self_: u32;
            fn mach_port_names(
                task: u32,
                names: *mut *mut u32,
                names_count: *mut u32,
                types: *mut *mut u32,
                types_count: *mut u32,
            ) -> i32;
            fn vm_deallocate(task: u32, address: usize, size: usize) -> i32;
        }
        let mut names = std::ptr::null_mut();
        let mut names_count = 0u32;
        let mut types = std::ptr::null_mut();
        let mut types_count = 0u32;
        let status = unsafe {
            mach_port_names(
                mach_task_self_,
                &mut names,
                &mut names_count,
                &mut types,
                &mut types_count,
            )
        };
        assert_eq!(status, 0);
        let received = unsafe {
            std::slice::from_raw_parts(types, types_count as usize)
                .iter()
                .filter(|&&flags| flags & RECEIVE != 0)
                .count()
        };
        unsafe {
            vm_deallocate(
                mach_task_self_,
                names as usize,
                names_count as usize * size_of::<u32>(),
            );
            vm_deallocate(
                mach_task_self_,
                types as usize,
                types_count as usize * size_of::<u32>(),
            );
        }
        received
    }

    #[test]
    fn watching_and_stopping_repeatedly_does_not_leak_mach_ports() {
        let poller = Poller::default();
        let system = System { poller };
        drop(system.watch(Box::new(|_| {})).unwrap());
        let before = receive_port_count();
        for _ in 0..30 {
            drop(system.watch(Box::new(|_| {})).unwrap());
        }
        let after = receive_port_count();
        assert!(
            after.saturating_sub(before) < 15,
            "receive mach ports grew from {before} to {after}"
        );
    }

    #[test]
    fn power_source_notification_wakes_run_loop_and_reports_source_change() {
        unsafe extern "C" {
            fn notify_post(name: *const c_char) -> u32;
        }
        let key = CString::new(format!(
            "com.tixxin.fuyu.test.power.{}",
            std::process::id()
        ))
        .unwrap();
        let (give, take) = mpsc::channel();
        let poller = Poller::default();
        let watch = watch_with_notify(
            &poller,
            key.clone(),
            Box::new(move |change| {
                let _ = give.send(change);
            }),
        )
        .unwrap();
        assert_eq!(unsafe { notify_post(key.as_ptr()) }, 0);
        assert_eq!(
            take.recv_timeout(Duration::from_secs(3)),
            Ok(Change::Source)
        );
        drop(watch);
    }

    #[test]
    #[ignore = "creates real IOKit power assertions and run loop watchers; run on a Mac in person"]
    fn real_power_assertions_and_watcher_start_and_stop_cleanly() {
        let holds = [false, true].map(|display| Requests.keep(display, "Fuyu test"));
        assert!(holds.iter().all(Result::is_ok));
        drop(holds);
        let poller = Poller::default();
        let system = System {
            poller: poller.clone(),
        };
        let _ = system.is_locked().unwrap();
        let _ = system.on_battery().unwrap();
        let watch = system.watch(Box::new(|_| {})).unwrap();
        drop(watch);
    }
}
