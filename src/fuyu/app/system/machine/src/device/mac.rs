use std::{
    ffi::{c_char, c_void},
    sync::mpsc::{self, RecvTimeoutError},
    thread,
    time::Duration,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_machine::device::InUse;

use super::{Found, Report, Sensors, rule::sorted};

mod bluetooth;

const SYSTEM_OBJECT: u32 = 1;
const ELEMENT_MAIN: u32 = 0;
const SCOPE_GLOBAL: u32 = u32::from_be_bytes(*b"glob");
const SCOPE_INPUT: u32 = u32::from_be_bytes(*b"inpt");
const DEVICES: u32 = u32::from_be_bytes(*b"dev#");
const RUNNING_SOMEWHERE: u32 = u32::from_be_bytes(*b"gone");
const STREAMS: u32 = u32::from_be_bytes(*b"stm#");
const PROCESSES: u32 = u32::from_be_bytes(*b"prs#");
const PROCESS_PID: u32 = u32::from_be_bytes(*b"ppid");
const PROCESS_INPUT: u32 = u32::from_be_bytes(*b"piri");
const ALPHA_SHIFT: u64 = 0x0001_0000;
const COMBINED_SESSION: i32 = 0;
const PATH_BYTES: u32 = 4096;
const POLL: Duration = Duration::from_secs(2);

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

#[link(name = "CoreMediaIO", kind = "framework")]
unsafe extern "C" {
    fn CMIOObjectGetPropertyDataSize(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn CMIOObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: u32,
        used: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
    ) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        qualifier_size: u32,
        qualifier: *const c_void,
        size: *mut u32,
        data: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGEventSourceFlagsState(state: i32) -> u64;
}

unsafe extern "C" {
    fn responsibility_get_pid_responsible_for_pid(pid: i32) -> i32;
    fn proc_pidpath(pid: i32, buffer: *mut c_void, size: u32) -> i32;
}

fn address(selector: u32, scope: u32) -> Address {
    Address {
        selector,
        scope,
        element: ELEMENT_MAIN,
    }
}

fn audio_size(object: u32, at: &Address) -> Option<u32> {
    let mut size = 0u32;
    let status =
        unsafe { AudioObjectGetPropertyDataSize(object, at, 0, std::ptr::null(), &mut size) };
    (status == 0).then_some(size)
}

fn audio_value(object: u32, selector: u32) -> Option<u32> {
    let at = address(selector, SCOPE_GLOBAL);
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    let status = unsafe {
        AudioObjectGetPropertyData(
            object,
            &at,
            0,
            std::ptr::null(),
            &mut size,
            (&raw mut value).cast(),
        )
    };
    (status == 0).then_some(value)
}

fn audio_list(selector: u32) -> Option<Vec<u32>> {
    let at = address(selector, SCOPE_GLOBAL);
    let reported = audio_size(SYSTEM_OBJECT, &at)?;
    let item = size_of::<u32>();
    let mut ids = vec![0u32; reported as usize / item];
    if ids.is_empty() {
        return Some(ids);
    }
    let capacity = (ids.len() * item) as u32;
    let mut size = capacity;
    let status = unsafe {
        AudioObjectGetPropertyData(
            SYSTEM_OBJECT,
            &at,
            0,
            std::ptr::null(),
            &mut size,
            ids.as_mut_ptr().cast(),
        )
    };
    ids.truncate((size as usize).min(capacity as usize) / item);
    (status == 0).then_some(ids)
}

fn camera_running() -> bool {
    let at = address(DEVICES, SCOPE_GLOBAL);
    let mut size = 0u32;
    let status = unsafe {
        CMIOObjectGetPropertyDataSize(SYSTEM_OBJECT, &at, 0, std::ptr::null(), &mut size)
    };
    if status != 0 {
        return false;
    }
    let item = size_of::<u32>();
    let mut ids = vec![0u32; size as usize / item];
    if ids.is_empty() {
        return false;
    }
    let capacity = (ids.len() * item) as u32;
    let mut used = 0u32;
    let status = unsafe {
        CMIOObjectGetPropertyData(
            SYSTEM_OBJECT,
            &at,
            0,
            std::ptr::null(),
            capacity,
            &mut used,
            ids.as_mut_ptr().cast(),
        )
    };
    if status != 0 {
        return false;
    }
    ids.truncate((used as usize).min(capacity as usize) / item);
    let running = address(RUNNING_SOMEWHERE, SCOPE_GLOBAL);
    ids.into_iter().any(|device| {
        let mut value = 0u32;
        let mut used = 0u32;
        let status = unsafe {
            CMIOObjectGetPropertyData(
                device,
                &running,
                0,
                std::ptr::null(),
                size_of::<u32>() as u32,
                &mut used,
                (&raw mut value).cast(),
            )
        };
        status == 0 && value != 0
    })
}

fn responsible_pid(pid: i32) -> i32 {
    let responsible = unsafe { responsibility_get_pid_responsible_for_pid(pid) };
    if responsible > 0 { responsible } else { pid }
}

fn app_name_from_path(path: &str) -> String {
    let bundle = path
        .split('/')
        .find_map(|part| part.strip_suffix(".app").filter(|name| !name.is_empty()));
    bundle
        .unwrap_or_else(|| path.rsplit('/').next().unwrap_or(""))
        .to_string()
}

fn app_name(pid: i32) -> String {
    let mut buffer = [0u8; PATH_BYTES as usize];
    let length = unsafe { proc_pidpath(pid, buffer.as_mut_ptr().cast(), PATH_BYTES) };
    let path = String::from_utf8_lossy(&buffer[..usize::try_from(length).unwrap_or(0)]);
    app_name_from_path(&path)
}

fn microphone_apps() -> Vec<String> {
    let Some(processes) = audio_list(PROCESSES) else {
        let any = audio_list(DEVICES)
            .unwrap_or_default()
            .into_iter()
            .any(|device| {
                let streams = address(STREAMS, SCOPE_INPUT);
                audio_size(device, &streams).is_some_and(|size| size > 0)
                    && audio_value(device, RUNNING_SOMEWHERE).is_some_and(|running| running != 0)
            });
        return if any { vec![String::new()] } else { Vec::new() };
    };
    let own = i32::try_from(std::process::id()).unwrap_or_default();
    let names = processes
        .into_iter()
        .filter(|&process| audio_value(process, PROCESS_INPUT).is_some_and(|running| running != 0))
        .filter_map(|process| audio_value(process, PROCESS_PID))
        .filter_map(|pid| i32::try_from(pid).ok())
        .filter(|&pid| pid > 0)
        .map(responsible_pid)
        .filter(|&pid| pid > 0 && pid != own)
        .map(app_name)
        .collect();
    sorted(names)
}

fn read_in_use() -> InUse {
    InUse::new(if camera_running() {
            vec![String::new()]
        } else {
            Vec::new()
        }, microphone_apps())
}

pub struct System;

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOServiceMatching(name: *const c_char) -> *mut c_void;
    fn IOServiceGetMatchingService(main_port: u32, matching: *mut c_void) -> u32;
    fn IOServiceOpen(service: u32, task: u32, kind: u32, connection: *mut u32) -> i32;
    fn IOServiceClose(connection: u32) -> i32;
    fn IOObjectRelease(object: u32) -> i32;
    fn IOHIDSetModifierLockState(connection: u32, selector: i32, on: bool) -> i32;
}

unsafe extern "C" {
    static mach_task_self_: u32;
}

const HID_PARAM_CONNECT: u32 = 1;
const HID_CAPS_LOCK_STATE: i32 = 1;

fn set_modifier_lock(on: bool) -> Result<()> {
    let failed = || Error::failed("macOS did not switch caps lock");
    unsafe {
        let matching = IOServiceMatching(c"IOHIDSystem".as_ptr());
        if matching.is_null() {
            return Err(failed());
        }
        let service = IOServiceGetMatchingService(0, matching);
        if service == 0 {
            return Err(failed());
        }
        let mut connection = 0;
        let opened = IOServiceOpen(service, mach_task_self_, HID_PARAM_CONNECT, &mut connection);
        IOObjectRelease(service);
        if opened != 0 {
            return Err(failed());
        }
        let result = IOHIDSetModifierLockState(connection, HID_CAPS_LOCK_STATE, on);
        IOServiceClose(connection);
        (result == 0).then_some(()).ok_or_else(failed)
    }
}

impl Sensors for System {
    fn peripherals(&self) -> Result<Vec<Found>> {
        bluetooth::connected()
    }

    fn in_use(&self) -> Result<InUse> {
        Ok(read_in_use())
    }

    fn caps_lock(&self) -> bool {
        (unsafe { CGEventSourceFlagsState(COMBINED_SESSION) }) & ALPHA_SHIFT != 0
    }

    fn num_lock(&self) -> bool {
        false
    }

    fn set_caps_lock(&self, on: bool) -> Result<()> {
        if self.caps_lock() == on {
            return Ok(());
        }
        set_modifier_lock(on)
    }

    fn watch_in_use(&self, mut report: Report) -> Result<Subscription> {
        let (stop, stopped) = mpsc::channel::<()>();
        let thread = thread::Builder::new()
            .name("fuyu-device-use".into())
            .spawn(move || {
                loop {
                    report(read_in_use());
                    if stopped.recv_timeout(POLL) != Err(RecvTimeoutError::Timeout) {
                        break;
                    }
                }
            })
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Subscription::new(move || {
            drop(stop);
            if thread.thread().id() != thread::current().id() {
                let _ = thread.join();
            }
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_name_takes_the_outermost_bundle_or_binary_name() {
        let helper = "/Applications/Google Chrome.app/Contents/Frameworks/Google Chrome Framework.framework/Helpers/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert_eq!(app_name_from_path(helper), "Google Chrome");
        assert_eq!(
            app_name_from_path("/System/Applications/FaceTime.app/Contents/MacOS/FaceTime"),
            "FaceTime"
        );
        assert_eq!(app_name_from_path("/usr/libexec/coreaudiod"), "coreaudiod");
        assert_eq!(app_name_from_path("/.app/tool"), "tool");
        assert_eq!(app_name_from_path(""), "");
    }

    #[test]
    fn selectors_match_apple_four_char_codes() {
        assert_eq!(DEVICES, 0x6465_7623);
        assert_eq!(RUNNING_SOMEWHERE, 0x676f_6e65);
        assert_eq!(PROCESSES, 0x7072_7323);
        assert_eq!(PROCESS_PID, 0x7070_6964);
        assert_eq!(PROCESS_INPUT, 0x7069_7269);
    }

    #[test]
    #[ignore = "reads real macOS camera, microphone and modifier state; run on a Mac in person"]
    fn real_sensors_answer_and_stop_watching() {
        let now = System.in_use().unwrap();
        assert_eq!(now.camera, sorted(now.camera.clone()));
        assert_eq!(now.microphone, sorted(now.microphone.clone()));
        assert!(!System.num_lock());
        let _ = System.caps_lock();
        let (give, take) = mpsc::channel();
        let watch = System
            .watch_in_use(Box::new(move |found| {
                let _ = give.send(found);
            }))
            .unwrap();
        assert!(take.recv_timeout(Duration::from_secs(5)).is_ok());
        drop(watch);
    }
}
