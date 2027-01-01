use std::{
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use windows::{
    Win32::{
        Foundation::{HWND, LPARAM, WPARAM},
        System::Threading::GetCurrentThreadId,
        UI::WindowsAndMessaging::{
            EnumThreadWindows, GetClassNameW, IDNO, IDRETRY, IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_OK, MB_RETRYCANCEL, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO,
            MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW, PostMessageW, WM_COMMAND,
        },
    },
    core::{BOOL, HSTRING},
};

use crate::words::Lang;

const LOOK: Duration = Duration::from_millis(100);
const BOX_CLASS: &str = "#32770";

fn show(title: &str, text: &str, buttons: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let style = buttons | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) }
}

pub fn ask(title: &str, text: &str, _: Lang) -> bool {
    show(title, text, MB_YESNO) == IDYES
}

pub fn ask_overwrite(title: &str, text: &str, _: Lang) -> bool {
    show(title, text, MB_YESNO | MB_DEFBUTTON2) == IDYES
}

unsafe extern "system" fn answer_no(window: HWND, _: LPARAM) -> BOOL {
    let mut class = [0u16; 16];
    let length = unsafe { GetClassNameW(window, &mut class) };
    if usize::try_from(length).is_ok_and(|length| String::from_utf16_lossy(&class[..length]) == BOX_CLASS) {
        _ = unsafe { PostMessageW(Some(window), WM_COMMAND, WPARAM(IDNO.0 as usize), LPARAM(0)) };
    }
    BOOL(1)
}

pub fn ask_removal(title: &str, text: &str, _: Lang, gone: &AtomicBool) -> bool {
    let asking = unsafe { GetCurrentThreadId() };
    let closed = AtomicBool::new(false);
    thread::scope(|scope| {
        scope.spawn(|| {
            while !closed.load(Ordering::SeqCst) {
                if gone.load(Ordering::SeqCst) {
                    _ = unsafe { EnumThreadWindows(asking, Some(answer_no), LPARAM(0)) };
                }
                thread::sleep(LOOK);
            }
        });
        let answer = show(title, text, MB_YESNO | MB_DEFBUTTON2);
        closed.store(true, Ordering::SeqCst);
        answer == IDYES
    })
}

pub fn retry(title: &str, text: &str, _: Lang) -> bool {
    show(title, text, MB_RETRYCANCEL) == IDRETRY
}

pub fn tell(title: &str, text: &str, _: Lang) {
    show(title, text, MB_OK);
}
