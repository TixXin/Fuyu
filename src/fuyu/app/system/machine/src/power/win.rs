use std::sync::Arc;

use app_system_base::{
    Error, OsResultExt, Result,
    subscription::Subscription,
    window::{Messages, Window},
};
use windows::{
    Win32::{
        System::RemoteDesktop::{
            NOTIFY_FOR_THIS_SESSION, WTS_CURRENT_SERVER_HANDLE, WTS_CURRENT_SESSION, WTSFreeMemory,
            WTSINFOEXW, WTSQuerySessionInformationW, WTSRegisterSessionNotification,
            WTSSessionInfoEx, WTSUnRegisterSessionNotification,
        },
        UI::WindowsAndMessaging::{
            PBT_APMRESUMEAUTOMATIC, PBT_APMSUSPEND, WM_POWERBROADCAST, WM_WTSSESSION_CHANGE,
            WTS_SESSION_LOCK, WTS_SESSION_UNLOCK,
        },
    },
    core::PWSTR,
};

use super::{Change, Report, Session};

const INFO_LEVEL: u32 = 1;
const LOCKED: i32 = 0;

pub struct System {
    pub messages: Arc<Messages>,
}

fn session_locked() -> Result<bool> {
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
            [Change::Lock, Change::Sleep, Change::Wake, Change::Unlock]
        );
        drop(window);
        drop(watch);
        assert!(!messages.is_running());
    }
}
