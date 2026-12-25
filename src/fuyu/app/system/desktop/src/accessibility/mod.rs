mod service;

#[cfg(windows)]
mod win;
#[cfg(windows)]
pub use win::System;

#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
pub use mac::System;

use std::{
    sync::{
        Arc,
        mpsc::{self, Receiver, RecvTimeoutError},
    },
    thread,
    time::Duration,
};

use app_system_base::{
    Code, Error, Result,
    contract::Out,
    flow::{Flow, Latest, hold},
    subscription::Subscription,
};
use fuyu_system_desktop::accessibility::Focused;

pub use service::AccessibilityService;

const FOCUS_POLL: Duration = Duration::from_millis(300);

pub type Reader = Box<dyn FnMut() -> Result<Focused>>;

pub trait Focus: Send + Sync {
    fn open_reader(&self) -> Reader;
}

pub fn watch_focused(focus: Arc<dyn Focus>, out: Out<Option<Focused>>) -> Flow {
    hold(move || {
        let (stop, stopped) = mpsc::channel::<()>();
        let latest = Latest::new(out);
        thread::Builder::new()
            .name("fuyu-focus".into())
            .spawn(move || follow(focus.as_ref(), &stopped, &latest))
            .map_err(|error| Error::failed(error.to_string()))?;
        Ok(Subscription::new(move || drop(stop)))
    })
}

fn follow(focus: &dyn Focus, stopped: &Receiver<()>, latest: &Latest<Option<Focused>>) {
    let mut read = focus.open_reader();
    loop {
        match read() {
            Ok(focused) => latest.publish(Some(focused)),
            Err(error) if error.code == Code::NotFound => latest.publish(None),
            Err(error) => {
                if error.code == Code::OsPermission {
                    latest.publish(None);
                }
                read = focus.open_reader();
            }
        }
        if stopped.recv_timeout(FOCUS_POLL) != Err(RecvTimeoutError::Timeout) {
            break;
        }
    }
}

#[cfg(test)]
mod tests;
