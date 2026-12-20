use std::sync::Arc;

use fuyu_kernel::caps_lock::{watch, Readers};
use tauri::AppHandle;

use crate::platform::input;
use crate::plugin_kernel::{builtins, worker::Worker};

const PLUGIN_ID: &str = "caps-lock";
const WATCHER: &str = "watcher";

#[cfg(windows)]
struct Uia {
    automation: windows::Win32::UI::Accessibility::IUIAutomation,
    _com: crate::win32::com::ComApartment,
}

#[cfg(windows)]
thread_local! {
    static UIA: std::cell::RefCell<Option<Uia>> = const { std::cell::RefCell::new(None) };
}

#[cfg(windows)]
fn is_other_app_password_field_focused() -> bool {
    UIA.with(|slot| {
        let mut slot = slot.borrow_mut();
        if slot.is_none() {
            let Ok(com) = crate::win32::com::ComApartment::multithreaded() else {
                return false;
            };
            let Ok(automation) = (unsafe { crate::win32::uia_list::automation() }) else {
                return false;
            };
            *slot = Some(Uia { automation, _com: com });
        }
        let Some(uia) = slot.as_ref() else {
            return false;
        };
        let Ok(element) = (unsafe { uia.automation.GetFocusedElement() }) else {
            *slot = None;
            return false;
        };
        let Ok(pid) = (unsafe { element.CurrentProcessId() }) else {
            return false;
        };
        if pid <= 0 || pid as u32 == std::process::id() {
            return false;
        }
        unsafe { element.CurrentIsPassword() }.map(|flag| flag.as_bool()).unwrap_or(false)
    })
}

#[cfg(not(windows))]
fn is_other_app_password_field_focused() -> bool {
    false
}

#[tauri::command]
pub fn get_caps_lock_state() -> bool {
    input::is_caps_lock_on()
}

#[tauri::command]
pub async fn turn_off_caps_lock() -> bool {
    input::turn_off_caps_lock()
}

pub(crate) fn init(app: &AppHandle) {
    let app = app.clone();
    let watcher = Worker::new("caps-lock", move |stop| {
        let readers = Readers {
            caps_lock_on: input::is_caps_lock_on,
            num_lock_on: input::is_num_lock_on,
            other_app_password_field_focused: is_other_app_password_field_focused,
        };
        watch(
            readers,
            |event, payload| {
                let _ = crate::island::entry::tell(&app, event, payload);
            },
            |interval| stop.wait(interval),
        );
    });
    if let Err(error) = builtins::register(PLUGIN_ID, WATCHER, Arc::new(watcher)) {
        eprintln!("[plugins-v3] {error}");
    }
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::caps_lock::get_caps_lock_state,
            crate::caps_lock::turn_off_caps_lock,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;
