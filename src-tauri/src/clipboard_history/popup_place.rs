use std::path::Path;

use super::{ClipboardHistoryItem, ClipboardHistoryItemKind, CopyAs, PopupLayout};

pub(crate) const WINDOW_LABEL: &str = "clipboard";
pub(super) const OPENED_EVENT: &str = "clipboard-popup-opened";
pub(super) const POINTER_GAP: i32 = 12;
pub(super) const TITLE_BAR_HEIGHT: f64 = 32.0;
pub(super) fn popup_size(layout: PopupLayout) -> (f64, f64) {
    let height = 527.0 + TITLE_BAR_HEIGHT;
    match layout {
        PopupLayout::Standard => (380.0, height),
        PopupLayout::Wide => (640.0, height),
    }
}

const TERMINAL_PROCESSES: &[&str] = &[
    "windowsterminal.exe",
    "openconsole.exe",
    "conhost.exe",
    "wezterm-gui.exe",
    "alacritty.exe",
    "mintty.exe",
    "tabby.exe",
    "hyper.exe",
    "warp.exe",
    "kitty.exe",
    "ghostty.exe",
    "terminal.app",
    "iterm.app",
    "warp.app",
    "ghostty.app",
    "kitty.app",
    "alacritty.app",
    "wezterm.app",
    "tabby.app",
    "hyper.app",
];

const REMOTE_PROCESSES: &[&str] = &[
    "mstsc.exe",
    "msrdc.exe",
    "windows365.exe",
    "vmconnect.exe",
    "vmware.exe",
    "vmware-vmx.exe",
    "virtualboxvm.exe",
    "teamviewer.exe",
    "anydesk.exe",
    "parsecd.exe",
    "rustdesk.exe",
    "todesk.exe",
    "sunloginclient.exe",
    "microsoft remote desktop.app",
    "windows app.app",
    "parallels desktop.app",
    "vmware fusion.app",
    "utm.app",
    "virtualboxvm.app",
    "teamviewer.app",
    "anydesk.app",
    "parsec.app",
    "rustdesk.app",
];

pub(super) const REMOTE_SETTLE_MS: u64 = 350;
pub(super) const MAX_TYPED_CHARS: usize = 2000;

fn process_name(path: &str) -> String {
    Path::new(path).file_name().and_then(|name| name.to_str()).unwrap_or_default().to_ascii_lowercase()
}

pub(super) fn is_terminal_process(path: &str) -> bool {
    TERMINAL_PROCESSES.contains(&process_name(path).as_str())
}

pub(super) fn is_remote_process(path: &str) -> bool {
    REMOTE_PROCESSES.contains(&process_name(path).as_str())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Keys {
    Paste,
    Type(String),
}

pub(super) fn typed_text(item: Option<&ClipboardHistoryItem>) -> Result<String, String> {
    let text = item
        .filter(|item| item.kind == ClipboardHistoryItemKind::Text && !item.masked)
        .and_then(|item| item.text.clone())
        .ok_or_else(|| "Only unmasked text entries can be typed out.".to_string())?;
    if text.chars().count() > MAX_TYPED_CHARS {
        return Err(format!("This entry is too long to type out (over {MAX_TYPED_CHARS} characters); paste it instead."));
    }
    Ok(text)
}

pub(super) fn place_by_pointer(pointer: (i32, i32), size: (i32, i32), area: (i32, i32, i32, i32), gap: i32) -> (i32, i32) {
    let (left, top, right, bottom) = area;
    let mut x = pointer.0 + gap;
    let mut y = pointer.1 + gap;
    if x + size.0 > right {
        x = pointer.0 - gap - size.0;
    }
    if y + size.1 > bottom {
        y = pointer.1 - gap - size.1;
    }
    (x.clamp(left, (right - size.0).max(left)), y.clamp(top, (bottom - size.1).max(top)))
}

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct PasteOptions {
    pub(super) plain: bool,
    pub(super) enter: bool,
    pub(super) copy_as: Option<CopyAs>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PasteOutcome {
    Sent,
    Off,
    NoTarget,
    #[cfg(target_os = "macos")]
    NoAccess,
    #[cfg(windows)]
    Elevated,
}

#[cfg(test)]
mod tests {
    use super::{is_remote_process, is_terminal_process, place_by_pointer, typed_text, MAX_TYPED_CHARS};
    use crate::clipboard_history::ClipboardHistoryItem;

    #[test]
    fn terminals_are_told_by_their_executable() {
        #[cfg(windows)]
        assert!(is_terminal_process(r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal\WindowsTerminal.exe"));
        assert!(is_terminal_process("/System/Applications/Utilities/Terminal.app"));
        assert!(is_terminal_process("/Applications/iTerm.app"));
        assert!(!is_terminal_process("/Applications/Safari.app"));
        assert!(is_terminal_process("wezterm-gui.exe"));
        #[cfg(windows)]
        assert!(!is_terminal_process(r"C:\Windows\explorer.exe"));
        assert!(!is_terminal_process(""));
    }

    #[test]
    fn the_popup_stays_on_the_work_area() {
        let area = (0, 0, 1920, 1040);
        assert_eq!(place_by_pointer((100, 100), (380, 480), area, 12), (112, 112));
        assert_eq!(place_by_pointer((1900, 1000), (380, 480), area, 12), (1508, 508));
        assert_eq!(place_by_pointer((10, 10), (2000, 480), area, 12), (0, 22));
    }

    #[test]
    fn remote_desktops_and_virtual_machines_are_told_by_their_executable() {
        assert!(is_remote_process("mstsc.exe"));
        assert!(is_remote_process("/Applications/Windows App.app"));
        assert!(is_remote_process("/Applications/Parallels Desktop.app"));
        assert!(!is_remote_process("/Applications/Safari.app"));
        assert!(!is_remote_process(""));
    }

    #[test]
    fn only_unmasked_text_of_a_sane_length_is_typed_out() {
        let entry = |kind: &str, text: String, masked: bool| -> ClipboardHistoryItem {
            serde_json::from_value(serde_json::json!({ "id": "a", "kind": kind, "hash": "h", "createdAt": 1, "copiedAt": 1, "preview": "p", "text": text, "image": null, "masked": masked }))
                .expect("item")
        };
        assert_eq!(typed_text(Some(&entry("text", "hello\nworld".into(), false))).as_deref(), Ok("hello\nworld"));
        assert!(typed_text(Some(&entry("text", "secret".into(), true))).is_err());
        assert!(typed_text(Some(&entry("files", "a".into(), false))).is_err());
        assert!(typed_text(Some(&entry("text", "x".repeat(MAX_TYPED_CHARS + 1), false))).is_err());
        assert!(typed_text(None).is_err());
    }
}
