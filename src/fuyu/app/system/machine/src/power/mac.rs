use std::{
    ffi::{CStr, CString, c_char, c_void},
    sync::{Arc, mpsc},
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

type CFTypeRef = *const c_void;
type SourceCallback = unsafe extern "C" fn(*mut c_void);
type InterestCallback = unsafe extern "C" fn(*mut c_void, u32, u32, *mut c_void);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFRunLoopCommonModes: CFTypeRef;
    fn CFStringCreateWithCString(
        allocator: CFTypeRef,
        text: *const c_char,
        encoding: u32,
    ) -> CFTypeRef;
    fn CFDictionaryGetValue(dictionary: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFBooleanGetValue(value: CFTypeRef) -> u8;
    fn CFEqual(one: CFTypeRef, other: CFTypeRef) -> u8;
    fn CFRelease(value: CFTypeRef);
    fn CFRunLoopGetCurrent() -> CFTypeRef;
    fn CFRunLoopAddSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFTypeRef);
    fn CFRunLoopRemoveSource(run_loop: CFTypeRef, source: CFTypeRef, mode: CFTypeRef);
    fn CFRunLoopRun();
    fn CFRunLoopStop(run_loop: CFTypeRef);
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
    fn IOPSCreateLimitedPowerNotification(
        callback: SourceCallback,
        context: *mut c_void,
    ) -> CFTypeRef;
    fn IOPMAssertionCreateWithName(
        kind: CFTypeRef,
        level: u32,
        name: CFTypeRef,
        assertion: *mut u32,
    ) -> i32;
    fn IOPMAssertionRelease(assertion: u32) -> i32;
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

pub struct Requests;

impl Wakefulness for Requests {
    fn keep(&self, display: bool, reason: &str) -> Result<Subscription> {
        let kind = Text::new(if display {
            c"PreventUserIdleDisplaySleep"
        } else {
            c"PreventUserIdleSystemSleep"
        });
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
    unsafe {
        let session = CGSessionCopyCurrentDictionary();
        if session.is_null() {
            return false;
        }
        let key = CFStringCreateWithCString(std::ptr::null(), KEY.as_ptr(), UTF8);
        let value = CFDictionaryGetValue(session, key);
        let locked = !value.is_null() && CFBooleanGetValue(value) != 0;
        CFRelease(key);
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
    if message == WILL_SLEEP {
        (listener.report)(Change::Sleep);
    }
    if message == HAS_POWERED_ON {
        (listener.report)(Change::Wake);
    }
    if message == WILL_SLEEP || message == CAN_SLEEP {
        unsafe { IOAllowPowerChange(listener.connection, argument as isize) };
    }
}

unsafe extern "C" fn source_changed(context: *mut c_void) {
    if let Some(listener) = unsafe { (context as *const Listener).as_ref() } {
        (listener.report)(Change::Source);
    }
}

struct RunLoop(CFTypeRef);

unsafe impl Send for RunLoop {}

fn serve(report: Arc<Report>, started: &mpsc::Sender<Option<RunLoop>>) {
    let listener = Box::into_raw(Box::new(Listener {
        connection: 0,
        report,
    }));
    let mut port = std::ptr::null_mut();
    let mut notifier = 0u32;
    let connection = unsafe {
        IORegisterForSystemPower(listener.cast(), &mut port, power_changed, &mut notifier)
    };
    if connection == 0 {
        let _ = started.send(None);
    } else {
        unsafe {
            (*listener).connection = connection;
            let run_loop = CFRunLoopGetCurrent();
            CFRunLoopAddSource(
                run_loop,
                IONotificationPortGetRunLoopSource(port),
                kCFRunLoopCommonModes,
            );
            let charger = IOPSCreateLimitedPowerNotification(source_changed, listener.cast());
            if !charger.is_null() {
                CFRunLoopAddSource(run_loop, charger, kCFRunLoopCommonModes);
            }
            let _ = started.send(Some(RunLoop(run_loop)));
            CFRunLoopRun();
            if !charger.is_null() {
                CFRunLoopRemoveSource(run_loop, charger, kCFRunLoopCommonModes);
                CFRelease(charger);
            }
            IODeregisterForSystemPower(&mut notifier);
            IOServiceClose(connection);
            IONotificationPortDestroy(port);
        }
    }
    drop(unsafe { Box::from_raw(listener) });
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
        let report = Arc::new(report);
        let (started, ready) = mpsc::channel();
        let theirs = Arc::clone(&report);
        let thread = thread::Builder::new()
            .name("fuyu-sleep-watch".into())
            .spawn(move || serve(theirs, &started))
            .map_err(|error| Error::failed(error.to_string()))?;
        let run_loop = ready
            .recv()
            .ok()
            .flatten()
            .ok_or_else(|| Error::failed("cannot listen for sleep and wake"))?;
        let mut locked = session_locked();
        let locks = self.poller.add(LOCK_POLL, move || {
            let now = session_locked();
            if std::mem::replace(&mut locked, now) != now {
                report(if now { Change::Lock } else { Change::Unlock });
            }
            Some(LOCK_POLL)
        });
        Ok(Subscription::new(move || {
            drop(locks);
            let run_loop = run_loop;
            while !thread.is_finished() {
                unsafe { CFRunLoopStop(run_loop.0) };
                thread::sleep(Duration::from_millis(1));
            }
            let _ = thread.join();
        }))
    }
}
