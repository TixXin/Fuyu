use std::sync::OnceLock;

use tauri::{AppHandle, Emitter};

use crate::clipboard_history::shortcut::binding_label;
#[cfg(windows)]
pub(crate) use fuyu_kernel::shortcut_capture::{capture_space_step, capture_system_shortcut};
pub(crate) use fuyu_kernel::shortcut_capture::is_active;

const SHORTCUT_CAPTURED_EVENT: &str = "shortcut-captured";
static APP: OnceLock<AppHandle> = OnceLock::new();

#[tauri::command]
pub fn set_shortcut_capture(app: AppHandle, enabled: bool) {
    let _ = APP.set(app);
    #[cfg(target_os = "macos")]
    crate::macos::hotkeys::set_interceptor(capture_hotkey);
    fuyu_kernel::shortcut_capture::set_capturing(enabled);
    #[cfg(windows)]
    crate::win32::win_key_hook::set_shortcut_capture(enabled);
}

pub(crate) fn capture(modifiers: u32, key_code: u32) -> bool {
    if !is_active() {
        return false;
    }
    if let (Some(app), Some(shortcut)) = (APP.get(), binding_label(modifiers, key_code)) {
        let _ = app.emit(SHORTCUT_CAPTURED_EVENT, shortcut);
    }
    true
}

#[cfg(windows)]
pub(crate) fn capture_hotkey_message(lparam: isize) -> bool {
    let modifiers = u32::try_from(lparam & 0xFFFF).unwrap_or(0);
    let key_code = u32::try_from((lparam >> 16) & 0xFFFF).unwrap_or(0);
    capture(modifiers, key_code)
}

#[cfg(target_os = "macos")]
fn capture_hotkey(hotkey: &global_hotkey::hotkey::HotKey) -> bool {
    use crate::clipboard_history::shortcut_macos::{binding_modifiers, virtual_key};
    capture(binding_modifiers(hotkey.mods), virtual_key(hotkey.key).unwrap_or(0))
}

macro_rules! tauri_commands {
    ($next:ident [$($done:tt)*] $($rest:tt)*) => {
        $next!([$($done)*
            crate::shortcut_capture::set_shortcut_capture,
        ] $($rest)*)
    };
}
pub(crate) use tauri_commands;

#[cfg(test)]
mod tests {
    use crate::clipboard_history::shortcut::{binding_label, MOD_ALT, MOD_SHIFT};
    use fuyu_kernel::shortcut_capture::KEY_SPACE;

    #[test]
    fn the_captured_system_shortcuts_are_labelled_by_the_shell() {
        assert_eq!(fuyu_kernel::shortcut_capture::MOD_ALT, MOD_ALT);
        assert_eq!(fuyu_kernel::shortcut_capture::MOD_SHIFT, MOD_SHIFT);
        assert_eq!(binding_label(MOD_ALT, KEY_SPACE).as_deref(), Some("Alt+Space"));
        assert_eq!(binding_label(MOD_ALT | MOD_SHIFT, KEY_SPACE).as_deref(), Some("Alt+Shift+Space"));
    }
}
