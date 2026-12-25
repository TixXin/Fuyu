use std::{
    process::{Command, Stdio},
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use app_system_base::{Error, Result};

const ONE_ATTEMPT: Duration = Duration::from_secs(2);
const PRIVACY_PAGE: &str =
    "x-apple.systempreferences:com.apple.preference.security?Privacy_ScreenCapture";

static ASKING: Mutex<Asking> = Mutex::new(Asking { last: None });

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Step {
    Ask,
    OpenSettings,
    Nothing,
}

#[derive(Default)]
pub(super) struct Asking {
    last: Option<Instant>,
}

impl Asking {
    pub fn refused(&mut self, now: Instant) -> Step {
        let step = match self.last {
            None => Step::Ask,
            Some(last) if now.saturating_duration_since(last) < ONE_ATTEMPT => {
                return Step::Nothing;
            }
            Some(_) => Step::OpenSettings,
        };
        self.last = Some(now);
        step
    }
}

pub(super) fn allowed() -> Result<()> {
    if unsafe { CGPreflightScreenCaptureAccess() } {
        return Ok(());
    }
    Err(Error::os_permission(
        "screen-recording",
        "screen recording is not allowed",
    ))
}

pub(super) fn allowed_or_ask() -> Result<()> {
    allowed().inspect_err(|_| {
        let mut asking = ASKING.lock().unwrap_or_else(PoisonError::into_inner);
        match asking.refused(Instant::now()) {
            Step::Ask => {
                unsafe { CGRequestScreenCaptureAccess() };
                asking.last = Some(Instant::now());
            }
            Step::OpenSettings => open_settings(),
            Step::Nothing => {}
        }
    })
}

fn open_settings() {
    let opened = Command::new("/usr/bin/open")
        .arg(PRIVACY_PAGE)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Err(error) = opened {
        eprintln!("the screen recording settings did not open: {error}");
    }
}
