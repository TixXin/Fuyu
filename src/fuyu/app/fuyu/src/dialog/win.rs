use windows::{
    Win32::UI::WindowsAndMessaging::{IDYES, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_STYLE, MessageBoxW},
    core::HSTRING,
};

use crate::words::Lang;

fn show(title: &str, text: &str, buttons: MESSAGEBOX_STYLE) -> bool {
    let style = buttons | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) == IDYES }
}

pub fn ask(title: &str, text: &str, _: Lang) -> bool {
    show(title, text, MB_YESNO)
}

pub fn tell(title: &str, text: &str, _: Lang) {
    show(title, text, MB_OK);
}
