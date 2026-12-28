use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use app_system_base::{Error, Result, subscription::Subscription};
use fuyu_system_machine::device::InUse;

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0},
        System::{
            Registry::{
                HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
                REG_NOTIFY_CHANGE_NAME, REG_QWORD, REG_VALUE_TYPE, RegCloseKey, RegEnumKeyExW,
                RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryValueExW,
            },
            Threading::{CreateEventW, SetEvent, WaitForMultipleObjects},
        },
        UI::Input::KeyboardAndMouse::{
            GetKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
            KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CAPITAL, VK_NUMLOCK,
        },
    },
    core::{HSTRING, PWSTR},
};

use super::{
    Found, Report, Sensors,
    rule::{app_label, holds_device, sorted},
};

mod bluetooth;

const SAFETY_RECHECK: Duration = Duration::from_secs(60);
const BLIND_RECHECK: Duration = Duration::from_secs(2);

const CONSENT_STORE: &str =
    r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const NON_PACKAGED: &str = "NonPackaged";
const CAMERA: &str = "webcam";
const MICROPHONE: &str = "microphone";

fn toggled(key: VIRTUAL_KEY) -> bool {
    (unsafe { GetKeyState(i32::from(key.0)) }) & 1 != 0
}

fn read_in_use() -> InUse {
    InUse::new(apps_using(CAMERA), apps_using(MICROPHONE))
}

fn tap(key: VIRTUAL_KEY) -> Result<()> {
    let press = |flags: KEYBD_EVENT_FLAGS| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: key,
                dwFlags: flags,
                ..Default::default()
            },
        },
    };
    let inputs = [press(KEYBD_EVENT_FLAGS(0)), press(KEYEVENTF_KEYUP)];
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        return Err(Error::failed("Windows did not take the key"));
    }
    Ok(())
}

pub struct System;

impl Sensors for System {
    fn in_use(&self) -> Result<InUse> {
        Ok(read_in_use())
    }

    fn caps_lock(&self) -> bool {
        toggled(VK_CAPITAL)
    }

    fn num_lock(&self) -> bool {
        toggled(VK_NUMLOCK)
    }

    fn set_caps_lock(&self, on: bool) -> Result<()> {
        if toggled(VK_CAPITAL) == on {
            return Ok(());
        }
        tap(VK_CAPITAL)
    }

    fn watch_in_use(&self, report: Report) -> Result<Subscription> {
        watch(report)
    }

    fn peripherals(&self) -> Result<Vec<Found>> {
        bluetooth::connected()
    }
}

fn watch(mut report: Report) -> Result<Subscription> {
    let stop = Arc::new(AtomicBool::new(false));
    let theirs = Arc::clone(&stop);
    let (opened, ready) = mpsc::channel();
    let thread = thread::Builder::new()
        .name("fuyu-device-use".into())
        .spawn(move || {
            let Some(mut consent) = ConsentWatch::open() else {
                return;
            };
            let _ = opened.send(consent.waker());
            while !theirs.load(Ordering::SeqCst) {
                report(read_in_use());
                let timeout = if consent.complete() {
                    SAFETY_RECHECK
                } else {
                    BLIND_RECHECK
                };
                consent.wait(timeout);
            }
        })
        .map_err(|error| Error::failed(error.to_string()))?;
    let wake = ready
        .recv()
        .map_err(|_| Error::failed("cannot watch the camera and microphone"))?;
    Ok(Subscription::new(move || {
        stop.store(true, Ordering::SeqCst);
        wake.signal();
        if thread.thread().id() != thread::current().id() {
            let _ = thread.join();
        }
    }))
}

struct Key(HKEY);

impl Key {
    fn open(path: &str, notify: bool) -> Option<Self> {
        let mut key = HKEY::default();
        let access = if notify { KEY_NOTIFY } else { KEY_READ };
        let status = unsafe {
            RegOpenKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(path),
                None,
                access,
                &mut key,
            )
        };
        (status == ERROR_SUCCESS).then_some(Self(key))
    }

    fn subkeys(&self) -> Vec<String> {
        let mut names = Vec::new();
        for index in 0.. {
            let mut name = [0u16; 260];
            let mut length = name.len() as u32;
            let status = unsafe {
                RegEnumKeyExW(
                    self.0,
                    index,
                    Some(PWSTR(name.as_mut_ptr())),
                    &mut length,
                    None,
                    None,
                    None,
                    None,
                )
            };
            if status != ERROR_SUCCESS {
                break;
            }
            names.push(String::from_utf16_lossy(&name[..length as usize]));
        }
        names
    }

    fn qword(&self, value: &str) -> Option<u64> {
        let mut kind = REG_VALUE_TYPE::default();
        let mut data = 0u64;
        let mut size = size_of::<u64>() as u32;
        let status = unsafe {
            RegQueryValueExW(
                self.0,
                &HSTRING::from(value),
                None,
                Some(&mut kind),
                Some((&raw mut data).cast()),
                Some(&mut size),
            )
        };
        (status == ERROR_SUCCESS && kind == REG_QWORD && size == 8).then_some(data)
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        let _ = unsafe { RegCloseKey(self.0) };
    }
}

fn apps_using(device: &str) -> Vec<String> {
    let base = format!(r"{CONSENT_STORE}\{device}");
    let mut apps = Vec::new();
    for (parent, packaged) in [
        (base.clone(), true),
        (format!(r"{base}\{NON_PACKAGED}"), false),
    ] {
        let Some(key) = Key::open(&parent, false) else {
            continue;
        };
        for name in key.subkeys() {
            if packaged && name == NON_PACKAGED {
                continue;
            }
            let Some(app) = Key::open(&format!(r"{parent}\{name}"), false) else {
                continue;
            };
            if holds_device(
                app.qword("LastUsedTimeStart"),
                app.qword("LastUsedTimeStop"),
            ) {
                apps.push(app_label(&name, packaged));
            }
        }
    }
    sorted(apps)
}

struct Event(HANDLE);

unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new() -> Option<Self> {
        unsafe { CreateEventW(None, false, false, None) }
            .ok()
            .map(Self)
    }

    fn signal(&self) {
        let _ = unsafe { SetEvent(self.0) };
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

struct Watched {
    key: Key,
    changed: Event,
}

impl Watched {
    fn arm(&self) -> bool {
        let filter = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME;
        let status = unsafe {
            RegNotifyChangeKeyValue(self.key.0, true, filter, Some(self.changed.0), true)
        };
        status == ERROR_SUCCESS
    }
}

struct ConsentWatch {
    wake: Arc<Event>,
    watched: Vec<Watched>,
}

impl ConsentWatch {
    fn open() -> Option<Self> {
        let wake = Arc::new(Event::new()?);
        let watched = [CAMERA, MICROPHONE]
            .iter()
            .filter_map(|device| {
                let key = Key::open(&format!(r"{CONSENT_STORE}\{device}"), true)?;
                let watched = Watched {
                    key,
                    changed: Event::new()?,
                };
                watched.arm().then_some(watched)
            })
            .collect();
        Some(Self { wake, watched })
    }

    fn waker(&self) -> Arc<Event> {
        Arc::clone(&self.wake)
    }

    fn complete(&self) -> bool {
        self.watched.len() == 2
    }

    fn wait(&mut self, timeout: Duration) {
        let handles: Vec<HANDLE> = std::iter::once(self.wake.0)
            .chain(self.watched.iter().map(|watched| watched.changed.0))
            .collect();
        let millis = u32::try_from(timeout.as_millis()).unwrap_or(u32::MAX - 1);
        let signalled = unsafe { WaitForMultipleObjects(&handles, false, millis) };
        let index = signalled.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index >= 1 && index < handles.len() && !self.watched[index - 1].arm() {
            self.watched.remove(index - 1);
        }
    }
}
