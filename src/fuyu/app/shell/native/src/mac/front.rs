use std::collections::HashSet;

use objc2_app_kit::NSWorkspace;

use super::fullscreen;
use crate::{
    rules::{
        browsers::{file_name, is_browser},
        front::{Front, FrontApp, FrontKind},
    },
    screen::Pixels,
};

fn process() -> Option<i32> {
    NSWorkspace::sharedWorkspace().frontmostApplication().map(|app| app.processIdentifier())
}

fn program(process: i32) -> Option<String> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    let length = unsafe { libc::proc_pidpath(process, path.as_mut_ptr().cast(), path.len() as u32) };
    path.truncate(usize::try_from(length).ok().filter(|length| *length > 0)?);
    Some(String::from_utf8_lossy(&path).into_owned())
}

pub(super) fn app(island: Pixels, before: Option<FrontApp>) -> Option<FrontApp> {
    let process = process()?;
    if u32::try_from(process).is_ok_and(|process| process == std::process::id()) {
        return before;
    }
    let path = program(process)?;
    let (here, maximized) = fullscreen::front(island, i64::from(process));
    Some(FrontApp { process: file_name(&path).to_owned(), here, maximized, browser: is_browser(&path, &HashSet::new()) })
}

#[must_use]
pub fn front() -> Option<Front> {
    process().map(|process| Front { id: process as isize, kind: FrontKind::Plain })
}
