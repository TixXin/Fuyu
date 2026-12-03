use std::sync::{Mutex, PoisonError};

use windows::{
    core::{BOOL, HSTRING},
    Win32::{
        Foundation::HWND,
        System::Console::{AttachConsole, FreeConsole, GetConsoleTitleW, GetConsoleWindow, SetConsoleCtrlHandler, SetConsoleTitleW},
        UI::WindowsAndMessaging::{GetAncestor, GA_ROOTOWNER},
    },
};

const TITLE_UNITS: usize = 1024;

static CONSOLE: Mutex<()> = Mutex::new(());

unsafe extern "system" fn swallow_control(_event: u32) -> BOOL {
    true.into()
}

fn with_console<T>(process_ids: &[u32], run: impl FnOnce() -> T) -> Option<T> {
    let _guard = CONSOLE.lock().unwrap_or_else(PoisonError::into_inner);
    unsafe {
        if !GetConsoleWindow().is_invalid() {
            return None;
        }
        SetConsoleCtrlHandler(Some(swallow_control), true).ok()?;
        let attached = process_ids.iter().any(|&process_id| AttachConsole(process_id).is_ok());
        let result = attached.then(run);
        if attached {
            let _ = FreeConsole();
        }
        let _ = SetConsoleCtrlHandler(Some(swallow_control), false);
        result
    }
}

pub(crate) fn host_window(process_ids: &[u32]) -> Option<HWND> {
    with_console(process_ids, || unsafe {
        let console = GetConsoleWindow();
        let host = GetAncestor(console, GA_ROOTOWNER);
        (!console.is_invalid() && !host.is_invalid() && host != console).then_some(host)
    })
    .flatten()
}

fn current_title() -> String {
    let mut title = vec![0u16; TITLE_UNITS];
    let length = unsafe { GetConsoleTitleW(&mut title) } as usize;
    String::from_utf16_lossy(&title[..length.min(TITLE_UNITS)])
}

pub(crate) fn swap_title(process_ids: &[u32], title: &str) -> Option<String> {
    with_console(process_ids, || {
        let previous = current_title();
        unsafe { SetConsoleTitleW(&HSTRING::from(title)) }.ok().map(|()| previous)
    })
    .flatten()
}

pub(crate) fn restore_title(process_ids: &[u32], marker: &str, previous: &str) {
    let _ = with_console(process_ids, || {
        if current_title() == marker {
            let _ = unsafe { SetConsoleTitleW(&HSTRING::from(previous)) };
        }
    });
}
