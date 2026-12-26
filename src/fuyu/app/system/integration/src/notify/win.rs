use std::{
    sync::{
        OnceLock,
        mpsc::{self, RecvTimeoutError},
    },
    time::Duration,
};

use app_system_base::{
    Error, OsResultExt, Result,
    main_thread::{MainThread, on_main},
};
use fuyu_system_integration::notify::{Access, Sender};
use windows::{
    UI::Notifications::{
        KnownNotificationBindings,
        Management::{UserNotificationListener, UserNotificationListenerAccessStatus},
        NotificationKinds, UserNotification,
    },
    Win32::System::Com::CoIncrementMTAUsage,
};

use super::{Center, Key, Shown};

const START_PATIENCE: Duration = Duration::from_secs(5);
const ANSWER_PATIENCE: Duration = Duration::from_secs(290);
const TICKS_PER_MS: i64 = 10_000;
const MS_FROM_1601_TO_1970: i64 = 11_644_473_600_000;

pub(super) struct System {
    main: MainThread,
    has_apartment: OnceLock<bool>,
}

impl System {
    pub fn new(main: MainThread) -> Self {
        Self {
            main,
            has_apartment: OnceLock::new(),
        }
    }

    fn listener(&self) -> Result<UserNotificationListener> {
        let start = || unsafe { CoIncrementMTAUsage() }.is_ok();
        if !self.has_apartment.get_or_init(start) {
            return Err(Error::failed("COM could not be started"));
        }
        UserNotificationListener::Current().os()
    }
}

impl Center for System {
    fn access(&self) -> Result<Access> {
        Ok(access_of(self.listener()?.GetAccessStatus().os()?))
    }

    fn ask(&self) -> Result<Access> {
        let question = on_main(&self.main, START_PATIENCE, || {
            UserNotificationListener::Current()?.RequestAccessAsync()
        })?
        .os()?;
        let (give, take) = mpsc::channel();
        question
            .when(move |answer| {
                let _ = give.send(answer);
            })
            .os()?;
        match take.recv_timeout(ANSWER_PATIENCE) {
            Ok(answer) => Ok(access_of(answer.os()?)),
            Err(RecvTimeoutError::Timeout) => Err(Error::timeout("the user did not answer")),
            Err(RecvTimeoutError::Disconnected) => Err(Error::failed("the question was dropped")),
        }
    }

    fn look(&self, see: &mut dyn FnMut(&dyn Shown)) -> Result<()> {
        let listener = self.listener()?;
        let asked = listener.GetNotificationsAsync(NotificationKinds::Toast);
        for toast in asked.os()?.join().os()? {
            see(&Toast(toast));
        }
        Ok(())
    }
}

struct Toast(UserNotification);

impl Shown for Toast {
    fn key(&self) -> Option<Key> {
        Some(Key {
            id: self.0.Id().ok()?,
            at_ms: since_1970(self.0.CreationTime().ok()?.UniversalTime),
        })
    }

    fn sender(&self) -> Option<Sender> {
        let app = self.0.AppInfo().ok()?;
        let name = app.DisplayInfo().and_then(|shown| shown.DisplayName());
        Some(Sender::new()
            .with_id(app.AppUserModelId().ok()?.to_string_lossy())
            .with_name(name.map(|name| name.to_string_lossy()).unwrap_or_default()))
    }

    fn texts(&self) -> Vec<String> {
        lines(&self.0).unwrap_or_default()
    }
}

fn lines(toast: &UserNotification) -> windows::core::Result<Vec<String>> {
    let kind = KnownNotificationBindings::ToastGeneric()?;
    let shown = toast.Notification()?.Visual()?.GetBinding(&kind)?;
    let mut lines = Vec::new();
    for line in shown.GetTextElements()? {
        lines.push(line.Text()?.to_string_lossy());
    }
    Ok(lines)
}

fn access_of(status: UserNotificationListenerAccessStatus) -> Access {
    match status {
        UserNotificationListenerAccessStatus::Allowed => Access::Allowed,
        UserNotificationListenerAccessStatus::Denied => Access::Denied,
        _ => Access::Undecided,
    }
}

fn since_1970(ticks: i64) -> i64 {
    ticks / TICKS_PER_MS - MS_FROM_1601_TO_1970
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn times_and_answers_of_windows_are_translated() {
        assert_eq!(since_1970(116_444_736_000_000_000), 0);
        assert_eq!(since_1970(132_223_104_000_000_000), 1_577_836_800_000);
        let known = [
            (
                UserNotificationListenerAccessStatus::Allowed,
                Access::Allowed,
            ),
            (UserNotificationListenerAccessStatus::Denied, Access::Denied),
            (
                UserNotificationListenerAccessStatus::Unspecified,
                Access::Undecided,
            ),
        ];
        for (status, access) in known {
            assert_eq!(access_of(status), access);
        }
    }

    #[test]
    #[ignore = "counts the notifications of this computer, if the user allowed that"]
    fn the_real_notification_centre_can_be_counted() {
        let system = System::new(Arc::new(|work| work()));
        if system.access() == Ok(Access::Allowed) {
            let mut count = 0;
            system.look(&mut |_| count += 1).unwrap();
            println!("{count}");
        }
    }
}
