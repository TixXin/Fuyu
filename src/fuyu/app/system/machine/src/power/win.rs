use std::sync::Arc;

use app_system_base::{
    Error, OsResultExt, Result,
    subscription::Subscription,
    window::{Messages, Window},
};
use windows::{
    Win32::{
        Foundation::HANDLE,
        System::Power::{
            GetSystemPowerStatus, PowerCreateRequest, PowerRequestDisplayRequired,
            PowerRequestSystemRequired, PowerSetRequest, SYSTEM_POWER_STATUS,
        },
        System::RemoteDesktop::{
            NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory,
            WTSINFOEXW, WTSQuerySessionInformationW, WTSRegisterSessionNotification,
            WTSSessionInfoEx, WTSUnRegisterSessionNotification,
        },
        System::Threading::{
            POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
        },
        UI::WindowsAndMessaging::{
            PBT_APMPOWERSTATUSCHANGE, PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, WM_POWERBROADCAST,
            WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        },
    },
    core::{Owned, PWSTR},
};

use super::{Change, Report, Session, Wakefulness};

const INFO_LEVEL: u32 = 1;
const LOCKED: i32 = 0;
const UNPLUGGED: u8 = 0;
const NO_BATTERY: u8 = 128;
const UNKNOWN: u8 = 255;

pub struct Requests;

struct Request(isize);

impl Drop for Request {
    fn drop(&mut self) {
        drop(unsafe { Owned::new(HANDLE(self.0 as *mut _)) });
    }
}

impl Wakefulness for Requests {
    fn keep(&self, display: bool, reason: &str) -> Result<Subscription> {
        let mut reason: Vec<u16> = reason.encode_utf16().chain([0]).collect();
        let context = REASON_CONTEXT {
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 {
                SimpleReasonString: PWSTR(reason.as_mut_ptr()),
            },
            ..Default::default()
        };
        let handle = unsafe { PowerCreateRequest(&context) }.os()?;
        let request = Request(handle.0 as isize);
        unsafe { PowerSetRequest(handle, PowerRequestSystemRequired) }.os()?;
        if display {
            unsafe { PowerSetRequest(handle, PowerRequestDisplayRequired) }.os()?;
        }
        Ok(Subscription::new(move || drop(request)))
    }
}

pub struct System {
    pub messages: Arc<Messages>,
}

pub(super) fn session_locked() -> Result<bool> {
    let mut buffer = PWSTR::null();
    let mut bytes = 0u32;
    unsafe {
        WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut buffer,
            &mut bytes,
        )
    }
    .os()?;
    let info = buffer.0.cast::<WTSINFOEXW>();
    let locked = if info.is_null() || (bytes as usize) < size_of::<WTSINFOEXW>() {
        Err(Error::failed("Windows did not describe the session"))
    } else {
        let info = unsafe { &*info };
        if info.Level == INFO_LEVEL {
            Ok(unsafe { info.Data.WTSInfoExLevel1.SessionFlags } == LOCKED)
        } else {
            Err(Error::unsupported(
                "Windows cannot tell whether it is locked",
            ))
        }
    };
    unsafe { WTSFreeMemory(buffer.0.cast()) };
    locked
}

fn uses_battery(status: &SYSTEM_POWER_STATUS) -> bool {
    let without = status.BatteryFlag != UNKNOWN && status.BatteryFlag & NO_BATTERY != 0;
    status.ACLineStatus == UNPLUGGED && !without
}

fn session_change(code: u32) -> Option<Change> {
    match code {
        WTS_SESSION_LOCK => Some(Change::Lock),
        WTS_SESSION_UNLOCK => Some(Change::Unlock),
        _ => None,
    }
}

fn power_change(code: u32) -> Option<Change> {
    match code {
        PBT_APMSUSPEND => Some(Change::Sleep),
        PBT_APMRESUMEAUTOMATIC => Some(Change::Wake),
        PBT_APMPOWERSTATUSCHANGE => Some(Change::Source),
        _ => None,
    }
}

fn listen(
    window: &Window,
    message: u32,
    read: fn(u32) -> Option<Change>,
    to: &Arc<Report>,
) -> Subscription {
    let report = Arc::clone(to);
    window.listen(message, move |received| {
        if let Some(change) = u32::try_from(received.wparam.0).ok().and_then(read) {
            report(change);
        }
        None
    })
}

impl Session for System {
    fn is_locked(&self) -> Result<bool> {
        session_locked()
    }

    fn on_battery(&self) -> Result<bool> {
        let mut status = SYSTEM_POWER_STATUS::default();
        unsafe { GetSystemPowerStatus(&mut status) }.os()?;
        Ok(uses_battery(&status))
    }

    fn watch(&self, report: Report) -> Result<Subscription> {
        let window = self.messages.open()?;
        let report = Arc::new(report);
        let power = listen(&window, WM_POWERBROADCAST, power_change, &report);
        let session = listen(&window, WM_WTSSESSION_CHANGE, session_change, &report);
        window.run(|handle| {
            unsafe { WTSRegisterSessionNotification(handle, NOTIFY_FOR_THIS_SESSION) }.os()
        })??;
        Ok(Subscription::new(move || {
            let _ = window.run(|handle| unsafe { WTSUnRegisterSessionNotification(handle) }.os());
            drop((power, session));
        }))
    }
}

#[cfg(test)]
#[path = "../../../../tests/desktop/win.rs"]
mod desktop;

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use windows::Win32::{
        Foundation::{LPARAM, WPARAM},
        UI::WindowsAndMessaging::SendMessageW,
    };

    use super::*;

    #[test]
    fn window_messages_become_changes_until_the_watch_is_dropped() {
        let messages = Arc::new(Messages::default());
        let system = System {
            messages: Arc::clone(&messages),
        };
        system.is_locked().unwrap();
        let (give, take) = mpsc::channel();
        let give = std::sync::Mutex::new(give);
        let watch = system
            .watch(Box::new(move |change| {
                let _ = give.lock().map(|give| give.send(change));
            }))
            .unwrap();
        let window = messages.open().unwrap();
        for (message, code) in [
            (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK),
            (WM_POWERBROADCAST, PBT_APMSUSPEND),
            (WM_POWERBROADCAST, PBT_APMRESUMEAUTOMATIC),
            (WM_POWERBROADCAST, PBT_APMPOWERSTATUSCHANGE),
            (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK),
        ] {
            let handle = window.handle();
            unsafe {
                SendMessageW(
                    handle,
                    message,
                    Some(WPARAM(code as usize)),
                    Some(LPARAM(0)),
                )
            };
        }
        let seen: Vec<Change> = take.try_iter().collect();
        assert_eq!(
            seen,
            [
                Change::Lock,
                Change::Sleep,
                Change::Wake,
                Change::Source,
                Change::Unlock
            ]
        );
        drop(window);
        drop(watch);
        assert!(!messages.is_running());
    }

    #[test]
    fn only_a_computer_with_a_battery_and_no_charger_runs_on_it() {
        let read = |line, flag| {
            uses_battery(&SYSTEM_POWER_STATUS {
                ACLineStatus: line,
                BatteryFlag: flag,
                ..Default::default()
            })
        };
        assert!(read(0, 1));
        assert!(read(0, 255));
        assert!(!read(1, 1));
        assert!(!read(0, 128));
        assert!(!read(255, 255));
    }

    #[test]
    fn windows_takes_a_request_with_and_without_the_display() {
        let _system = Requests.keep(false, "Fuyu test").expect("保持系统唤醒");
        if !desktop::available("保持显示器唤醒") {
            return;
        }
        let _display = Requests.keep(true, "Fuyu test").expect("保持显示器唤醒");
    }
}
