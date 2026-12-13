#[cfg(windows)]
use windows::Win32::System::Registry::HKEY_CURRENT_USER;

#[cfg(windows)]
use crate::win32;
#[cfg(windows)]
use fuyu_kernel::system::accent_color::accent_hex;

#[cfg(windows)]
const DWM_KEY: &str = r"Software\Microsoft\Windows\DWM";

#[cfg(windows)]
#[tauri::command]
pub fn get_windows_accent_color() -> Option<String> {
    win32::registry::read_u32(HKEY_CURRENT_USER, DWM_KEY, "AccentColor").map(accent_hex)
}

#[cfg(target_os = "macos")]
#[tauri::command]
pub fn get_windows_accent_color() -> Option<String> {
    fuyu_kernel::system::accent_color::macos_accent_color()
}
