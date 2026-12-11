use windows::Win32::System::Console::{AttachConsole, GetConsoleWindow, ATTACH_PARENT_PROCESS};

pub(crate) fn attach() {
    unsafe {
        if GetConsoleWindow().is_invalid() {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
}
