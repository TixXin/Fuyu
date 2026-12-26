use windows::{
    Win32::UI::WindowsAndMessaging::{IDRETRY, IDYES, MB_ICONWARNING, MB_OK, MB_RETRYCANCEL, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW},
    core::HSTRING,
};

use crate::words::Lang;

fn show(title: &str, text: &str, buttons: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    let style = buttons | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) }
}

pub fn ask(title: &str, text: &str, _: Lang) -> bool {
    show(title, text, MB_YESNO) == IDYES
}

pub fn retry(title: &str, text: &str, _: Lang) -> bool {
    show(title, text, MB_RETRYCANCEL) == IDRETRY
}

pub fn tell(title: &str, text: &str, _: Lang) {
    show(title, text, MB_OK);
}
