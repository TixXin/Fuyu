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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Front {
    window: isize,
    process: u32,
}

impl Front {
    #[cfg(windows)]
    pub(crate) fn now() -> Self {
        use crate::win32::{process, window};
        let front = window::foreground_window();
        Self { window: front.0 as isize, process: process::window_process_id(front) }
    }

    #[cfg(not(windows))]
    pub(crate) fn now() -> Self {
        let process = crate::macos::apps::frontmost_pid().and_then(|pid| u32::try_from(pid).ok());
        Self { window: 0, process: process.unwrap_or(0) }
    }

    pub(super) fn is_in_front(self) -> bool {
        self == Self::now()
    }

    #[cfg(windows)]
    pub(super) fn owns(self, process: u32) -> bool {
        use crate::win32::{process as programs, window};
        let window = windows::Win32::Foundation::HWND(self.window as *mut _);
        process == self.process || window::child_process_ids(window).contains(&process) || is_same_program(programs::image_path(self.process), programs::image_path(process))
    }

    #[cfg(windows)]
    pub(super) fn has_been_left(self) -> Option<bool> {
        let now = Self::now();
        (now.window != 0).then(|| now.process != self.process && now.process != std::process::id())
    }
}

#[cfg(any(windows, test))]
fn is_same_program(target: Option<String>, other: Option<String>) -> bool {
    target.zip(other).is_some_and(|(target, other)| target.eq_ignore_ascii_case(&other))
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
pub(super) fn reach(front: Front) -> Reach {
    use crate::win32::process;
    match front.process {
        0 => Reach::Open,
        target => reach_of(process::is_elevated(target), process::is_elevated(std::process::id())),
    }
}

#[cfg(not(windows))]
pub(super) fn reach(_front: Front) -> Reach {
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
const COPY_WITHOUT_OWNER: [&str; 2] = ["alacritty.exe", "wezterm-gui.exe"];

#[cfg(any(windows, test))]
fn program_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or_default().to_ascii_lowercase()
}

#[cfg(any(windows, test))]
fn copies_without_owner(path: &str) -> bool {
    COPY_WITHOUT_OWNER.contains(&program_name(path).as_str())
}

#[cfg(windows)]
pub(super) fn leaves_no_owner(front: Front) -> bool {
    crate::win32::process::image_path(front.process).is_some_and(|path| copies_without_owner(&path))
}

#[cfg(any(windows, test))]
fn keys_for(class: &str, path: &str) -> CopyKeys {
    let name = program_name(path);
    if class == CONSOLE_CLASS || COPY_WITH_INSERT.contains(&name.as_str()) {
        CopyKeys::CtrlInsert
    } else if COPY_WITH_SHIFT_C.contains(&name.as_str()) {
        CopyKeys::CtrlShiftC
    } else {
        CopyKeys::Standard
    }
}

#[cfg(windows)]
pub(super) fn copy_keys(front: Front) -> CopyKeys {
    use crate::win32::{process, window};
    let path = process::image_path(front.process).unwrap_or_default();
    keys_for(&window::class_name(windows::Win32::Foundation::HWND(front.window as *mut _)), &path)
}

#[cfg(not(windows))]
pub(super) fn copy_keys(_front: Front) -> CopyKeys {
    CopyKeys::Standard
}

#[cfg(windows)]
pub(super) fn is_browser(front: Front) -> bool {
    use fuyu_kernel::system::{browsers, foreground_app::file_name};
    crate::win32::process::image_path(front.process)
        .is_some_and(|path| file_name(&path).is_some_and(|process| browsers::is_browser(&path, &process)))
}

#[cfg(not(windows))]
pub(super) fn is_browser(_front: Front) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::{copies_without_owner, is_same_program, keys_for, reach_of, CopyKeys, Reach};

    #[test]
    fn a_helper_process_counts_as_the_same_program_only_when_both_paths_are_known() {
        let reader = || Some(r"C:\Reader\Reader.exe".to_string());
        assert!(is_same_program(reader(), Some(r"c:\reader\READER.EXE".to_string())));
        assert!(!is_same_program(reader(), Some(r"C:\Vault\Vault.exe".to_string())));
        assert!(!is_same_program(None, None));
    }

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
    fn terminals_that_copy_without_an_owner_are_told_from_programs_that_leave_one() {
        for path in [r"C:\Program Files\Alacritty\alacritty.exe", r"C:\Program Files\WezTerm\WezTerm-GUI.exe"] {
            assert!(copies_without_owner(path), "{path}");
        }
        for path in [r"C:\Program Files\Tabby\Tabby.exe", r"C:\Windows\System32\notepad.exe", ""] {
            assert!(!copies_without_owner(path), "{path}");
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
