use windows::{
    core::HSTRING,
    Win32::UI::WindowsAndMessaging::{MessageBoxW, IDCONTINUE, IDTRYAGAIN, MB_CANCELTRYCONTINUE, MB_DEFBUTTON2, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST},
};

pub enum Answer {
    Retry,
    Continue,
    Cancel,
}

pub fn ask_to_retry(title: &str, text: &str) -> Answer {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    let style = MB_CANCELTRYCONTINUE | MB_DEFBUTTON2 | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND;
    match unsafe { MessageBoxW(None, &text, &title, style) } {
        IDTRYAGAIN => Answer::Retry,
        IDCONTINUE => Answer::Continue,
        _ => Answer::Cancel,
    }
}

pub fn show_warning(title: &str, text: &str) {
    let title = HSTRING::from(title);
    let text = HSTRING::from(text);
    unsafe {
        MessageBoxW(None, &text, &title, MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND);
    }
}
