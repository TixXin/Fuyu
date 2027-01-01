use objc2::{msg_send, rc::Retained, runtime::AnyObject};
use objc2_app_kit::{NSApplicationActivationPolicy, NSRunningApplication, NSWorkspace};
use objc2_foundation::NSString;

use super::fullscreen;
use crate::{
    rules::{
        browsers::file_name,
        front::{Front, FrontApp, FrontKind, OpenApp, listed},
        mac::is_mac_browser,
    },
    screen::Pixels,
};

pub(super) fn process() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier()).filter(|&pid| pid > 0)
}

fn url_path(url: Option<Retained<AnyObject>>) -> Option<String> {
    let path: Option<Retained<NSString>> = unsafe { msg_send![&*url?, path] };
    path.map(|path| path.to_string().trim_end_matches('/').to_owned()).filter(|path| !path.is_empty())
}

pub(super) fn program(process: i32) -> Option<String> {
    if process <= 0 {
        return None;
    }
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe { libc::proc_pidpath(process, path.as_mut_ptr().cast(), path.len() as u32) };
    if let Some(length) = usize::try_from(length).ok().filter(|&length| length > 0) {
        path.truncate(length.min(path.len()));
        return Some(String::from_utf8_lossy(&path).into_owned());
    }
    let app = NSRunningApplication::runningApplicationWithProcessIdentifier(process)?;
    let executable: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, executableURL] };
    url_path(executable).or_else(|| {
        let bundle: Option<Retained<AnyObject>> = unsafe { msg_send![&*app, bundleURL] };
        url_path(bundle)
    })
}

pub(super) fn app(island: Pixels, before: Option<FrontApp>) -> Option<FrontApp> {
    app_at(process(), before, |pid| fullscreen::front(island, pid))
}

pub(super) fn app_at(
    pid: Option<i32>,
    before: Option<FrontApp>,
    locate: impl FnOnce(i64) -> Option<(bool, bool)>,
) -> Option<FrontApp> {
    let process = pid?;
    if u32::try_from(process).is_ok_and(|process| process == std::process::id()) {
        return before;
    }
    let path = program(process)?;
    let name = file_name(path.trim_end_matches(['/', '\\']));
    if name.is_empty() {
        return None;
    }
    let (here, maximized) = locate(i64::from(process)).unwrap_or((true, false));
    Some(FrontApp { process: name.to_owned(), here, maximized, browser: is_mac_browser(&path) })
}

#[must_use]
pub fn front() -> Option<Front> {
    process().map(|process| Front { id: process as isize, kind: FrontKind::Plain })
}

#[must_use]
pub fn open_apps() -> Vec<OpenApp> {
    let own = std::process::id();
    listed(NSWorkspace::sharedWorkspace().runningApplications().iter().filter_map(|app| {
        let process = app.processIdentifier();
        if app.activationPolicy() != NSApplicationActivationPolicy::Regular || u32::try_from(process).is_ok_and(|process| process == own) {
            return None;
        }
        let path = program(process)?;
        let file = file_name(path.trim_end_matches('/')).to_owned();
        let name = app.localizedName().map_or_else(|| file.clone(), |name| name.to_string());
        (!file.is_empty()).then_some(OpenApp { process: file, name })
    }).collect())
}
