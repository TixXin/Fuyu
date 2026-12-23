#[cfg(any(windows, test))]
use std::collections::VecDeque;
#[cfg(windows)]
use std::sync::{Mutex, PoisonError};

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

    #[cfg(windows)]
    pub(super) fn remember_owner(self) {
        if let Some(path) = crate::win32::process::image_path(self.process) {
            OWNERS.lock().unwrap_or_else(PoisonError::into_inner).remember(path);
        }
    }

    #[cfg(windows)]
    pub(super) fn has_left_owner(self) -> bool {
        crate::win32::process::image_path(self.process)
            .is_some_and(|path| OWNERS.lock().unwrap_or_else(PoisonError::into_inner).has(&path))
    }
}

#[cfg(any(windows, test))]
const OWNERS_LIMIT: usize = 64;

#[cfg(windows)]
static OWNERS: Mutex<Owners> = Mutex::new(Owners::new());

#[cfg(any(windows, test))]
struct Owners(VecDeque<String>);

#[cfg(any(windows, test))]
impl Owners {
    const fn new() -> Self {
        Self(VecDeque::new())
    }

    fn remember(&mut self, path: String) {
        self.0.retain(|known| !known.eq_ignore_ascii_case(&path));
        if self.0.len() >= OWNERS_LIMIT {
            self.0.pop_front();
        }
        self.0.push_back(path);
    }

    fn has(&self, path: &str) -> bool {
        self.0.iter().any(|known| known.eq_ignore_ascii_case(path))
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
    use super::{is_same_program, keys_for, reach_of, CopyKeys, Owners, Reach, OWNERS_LIMIT};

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
    fn a_program_that_left_an_owner_is_known_by_its_whole_path() {
        let mut owners = Owners::new();
        owners.remember(r"C:\Reader\Reader.exe".to_string());
        assert!(owners.has(r"c:\reader\READER.EXE"));
        assert!(!owners.has(r"D:\Portable\Reader.exe"));
        assert!(!owners.has("Reader.exe"));
    }

    #[test]
    fn only_the_programs_that_left_an_owner_most_recently_are_remembered() {
        let path = |index: usize| format!(r"C:\Programs\{index}.exe");
        let mut owners = Owners::new();
        (0..OWNERS_LIMIT).for_each(|index| owners.remember(path(index)));
        owners.remember(path(0));
        owners.remember(path(OWNERS_LIMIT));
        assert_eq!(owners.0.len(), OWNERS_LIMIT);
        assert!(owners.has(&path(0)) && owners.has(&path(OWNERS_LIMIT)));
        assert!(!owners.has(&path(1)));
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
