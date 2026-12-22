#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) enum CopyKeys {
    Standard,
    CtrlInsert,
    CtrlShiftC,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(windows), allow(dead_code))]
pub(super) enum Reach {
    Open,
    Unsure,
    Elevated,
}

#[cfg(any(windows, test))]
fn reach_of(target: Option<bool>, own: Option<bool>) -> Reach {
    match (target, own) {
        (_, Some(true)) | (Some(false), _) => Reach::Open,
        (Some(true), _) => Reach::Elevated,
        (None, _) => Reach::Unsure,
    }
}

#[cfg(windows)]
pub(super) fn reach() -> Reach {
    use crate::win32::{process, window};
    match process::window_process_id(window::foreground_window()) {
        0 => Reach::Open,
        target => reach_of(process::is_elevated(target), process::is_elevated(std::process::id())),
    }
}

#[cfg(not(windows))]
pub(super) fn reach() -> Reach {
    Reach::Open
}

#[cfg(any(windows, test))]
const CONSOLE_CLASS: &str = "ConsoleWindowClass";
#[cfg(any(windows, test))]
const COPY_WITH_INSERT: [&str; 11] = [
    "conemu.exe",
    "conemu64.exe",
    "conhost.exe",
    "kitty.exe",
    "mintty.exe",
    "mobaxterm.exe",
    "openconsole.exe",
    "putty.exe",
    "securecrt.exe",
    "windowsterminal.exe",
    "xshell.exe",
];
#[cfg(any(windows, test))]
const COPY_WITH_SHIFT_C: [&str; 7] =
    ["alacritty.exe", "ghostty.exe", "hyper.exe", "tabby.exe", "termius.exe", "warp.exe", "wezterm-gui.exe"];

#[cfg(any(windows, test))]
fn keys_for(class: &str, path: &str) -> CopyKeys {
    let name = path.rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase();
    if class == CONSOLE_CLASS || COPY_WITH_INSERT.contains(&name.as_str()) {
        CopyKeys::CtrlInsert
    } else if COPY_WITH_SHIFT_C.contains(&name.as_str()) {
        CopyKeys::CtrlShiftC
    } else {
        CopyKeys::Standard
    }
}

#[cfg(windows)]
pub(super) fn copy_keys() -> CopyKeys {
    use crate::win32::{process, window};
    let target = window::foreground_window();
    let path = process::image_path(process::window_process_id(target)).unwrap_or_default();
    keys_for(&window::class_name(target), &path)
}

#[cfg(not(windows))]
pub(super) fn copy_keys() -> CopyKeys {
    CopyKeys::Standard
}

#[cfg(test)]
mod tests {
    use super::{keys_for, reach_of, CopyKeys, Reach};

    #[test]
    fn a_terminal_is_never_sent_the_keys_that_interrupt_a_command() {
        for path in [
            r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.22\WindowsTerminal.exe",
            r"C:\Program Files\Git\usr\bin\mintty.exe",
            r"C:\Program Files\PuTTY\PUTTY.EXE",
        ] {
            assert_eq!(keys_for("Some.Window", path), CopyKeys::CtrlInsert, "{path}");
        }
        for path in [r"C:\Program Files\Alacritty\alacritty.exe", r"C:\Program Files\WezTerm\wezterm-gui.exe"] {
            assert_eq!(keys_for("Window Class", path), CopyKeys::CtrlShiftC, "{path}");
        }
    }

    #[test]
    fn a_window_that_runs_as_administrator_is_out_of_reach_unless_fuyu_does_too() {
        assert_eq!(reach_of(Some(true), Some(false)), Reach::Elevated);
        assert_eq!(reach_of(Some(true), Some(true)), Reach::Open);
        assert_eq!(reach_of(Some(false), Some(false)), Reach::Open);
        assert_eq!(reach_of(None, Some(false)), Reach::Unsure);
        assert_eq!(reach_of(None, Some(true)), Reach::Open);
    }

    #[test]
    fn a_classic_console_is_told_by_its_window_because_it_reports_the_shell_as_its_program() {
        assert_eq!(keys_for("ConsoleWindowClass", r"C:\Windows\System32\cmd.exe"), CopyKeys::CtrlInsert);
        assert_eq!(keys_for("ConsoleWindowClass", ""), CopyKeys::CtrlInsert);
    }

    #[test]
    fn other_programs_are_copied_from_as_before() {
        for path in [r"C:\Windows\explorer.exe", r"C:\Program Files\Microsoft VS Code\Code.exe", ""] {
            assert_eq!(keys_for("Chrome_WidgetWin_1", path), CopyKeys::Standard, "{path}");
        }
    }
}
