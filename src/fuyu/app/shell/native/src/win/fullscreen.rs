use windows::{
    Win32::{
        Foundation::{CloseHandle, HWND, LPARAM},
        System::Threading::{GetCurrentProcessId, OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW},
        UI::{
            Shell::{QUNS_BUSY, QUNS_NOT_PRESENT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
            WindowsAndMessaging::*,
        },
    },
    core::{BOOL, PWSTR},
};

use super::{order, screens::screens};
use crate::{
    rules::fullscreen::{
        Fullscreen,
        windows::{Look, Report, is_listed, judge, unless_away},
    },
    screen::Pixels,
};

const LONGEST_PATH: usize = 32_768;

unsafe extern "system" fn keep(window: HWND, list: LPARAM) -> BOOL {
    unsafe { &mut *(list.0 as *mut Vec<HWND>) }.push(window);
    BOOL(1)
}

pub(super) fn report() -> Report {
    match unsafe { SHQueryUserNotificationState() } {
        Ok(QUNS_NOT_PRESENT) => Report::Away,
        Ok(QUNS_BUSY) => Report::Busy,
        Ok(QUNS_RUNNING_D3D_FULL_SCREEN) => Report::Exclusive,
        Ok(QUNS_PRESENTATION_MODE) => Report::Presenting,
        _ => Report::Nothing,
    }
}

pub(super) fn program(process: u32) -> Option<String> {
    unsafe {
        let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, process).ok()?;
        let mut path = vec![0u16; LONGEST_PATH];
        let mut length = path.len() as u32;
        let read = QueryFullProcessImageNameW(handle, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length);
        drop(CloseHandle(handle));
        read.ok().map(|()| String::from_utf16_lossy(&path[..length as usize]))
    }
}

fn read(window: HWND, never: &[String]) -> Option<Look> {
    let shown = unsafe { IsWindowVisible(window).as_bool() && !IsIconic(window).as_bool() };
    if !shown || order::is_cloaked(window) {
        return None;
    }
    let plain = WINDOW_STYLE(unsafe { GetWindowLongPtrW(window, GWL_STYLE) } as u32);
    let extra = order::style(window);
    let process = order::owner_process(window);
    let mut look = Look {
        window: window.0 as isize,
        process,
        class: order::class(window),
        area: order::frame(window)?,
        screen: order::screen_of(window)?.0,
        own: process == unsafe { GetCurrentProcessId() },
        owned: unsafe { GetWindow(window, GW_OWNER) }.is_ok_and(|owner| !owner.is_invalid()),
        overlay: (extra & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT)).0 != 0,
        topmost: order::is_topmost(window),
        maximized: unsafe { IsZoomed(window) }.as_bool(),
        titled: plain.contains(WS_CAPTION),
        sizable: plain.contains(WS_THICKFRAME),
        listed: false,
    };
    look.listed = !never.is_empty() && look.is_program() && look.fills() && program(process).is_some_and(|path| is_listed(never, &path));
    Some(look)
}

pub(super) fn all(never: &[String]) -> Vec<Look> {
    let mut found: Vec<HWND> = Vec::new();
    drop(unsafe { EnumWindows(Some(keep), LPARAM((&raw mut found) as isize)) });
    found.into_iter().filter_map(|window| read(window, never)).collect()
}

pub(super) fn look(island: HWND, never: &[String], before: Fullscreen) -> Fullscreen {
    let report = report();
    unless_away(report, before, || judged(report, island, never, before))
}

fn judged(report: Report, island: HWND, never: &[String], before: Fullscreen) -> Fullscreen {
    let never = if report == Report::Exclusive { &[] } else { never };
    let front = order::front().and_then(|front| read(front, never));
    if front.as_ref().is_some_and(|front| front.own && front.fills()) {
        return before;
    }
    let Some((screen, _)) = order::screen_of(island) else { return before };
    judge(report, screen, front.as_ref(), || all(never))
}

#[must_use]
pub fn covered() -> Vec<Pixels> {
    let report = report();
    let front = order::front().and_then(|front| read(front, &[]));
    let every = std::cell::OnceCell::new();
    let is_covered = |screen: &Pixels| judge(report, *screen, front.as_ref(), || every.get_or_init(|| all(&[])).clone()).here;
    screens().into_iter().map(|screen| screen.area).filter(is_covered).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_are_read_from_front_to_back_without_the_hidden_ones() {
        for look in all(&["no-such-program".to_owned()]) {
            assert!(look.process != 0 && !look.listed && !look.screen.is_empty(), "{look:?}");
        }
    }

    #[test]
    fn only_whole_screens_are_covered() {
        let known = screens();
        assert!(covered().iter().all(|taken| known.iter().any(|screen| screen.area == *taken)));
    }

    #[test]
    fn a_program_is_known_by_its_file() {
        let own = program(unsafe { GetCurrentProcessId() }).unwrap();
        let running = std::env::current_exe().unwrap();
        assert!(is_listed(&[running.file_name().unwrap().to_string_lossy().into_owned()], &own));
        assert_eq!(program(0), None);
    }
}
