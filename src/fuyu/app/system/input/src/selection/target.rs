#[cfg(any(windows, test))]
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyKeys {
    Standard,
    CtrlInsert,
    CtrlShiftC,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reach {
    Open,
    Unsure,
    Elevated,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Front {
    pub window: isize,
    pub process: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Program {
    pub path: String,
    pub class: String,
}

const KEEPS_SECRETS: [&str; 14] = [
    "1password",
    "bitwarden",
    "keepass",
    "keepassxc",
    "lastpass",
    "dashlane",
    "enpass",
    "keychain access",
    "passwords",
    "consent",
    "credentialuibroker",
    "securityagent",
    "coreautha",
    "localauthentication",
];

const BROWSERS: [&str; 15] = [
    "chrome",
    "msedge",
    "firefox",
    "brave",
    "opera",
    "vivaldi",
    "arc",
    "zen",
    "chromium",
    "360chrome",
    "360chromex",
    "360se",
    "safari",
    "google chrome",
    "microsoft edge",
];

impl Program {
    fn stem(&self) -> String {
        let path = self.path.trim_end_matches(['/', '\\']);
        let file = path.rsplit(['/', '\\']).next().unwrap_or_default();
        let file = file.to_ascii_lowercase();
        let stem = file
            .strip_suffix(".exe")
            .or_else(|| file.strip_suffix(".app"));
        stem.unwrap_or(&file).to_owned()
    }

    pub fn keeps_secrets(&self) -> bool {
        let stem = self.stem();
        KEEPS_SECRETS.iter().any(|name| stem.contains(name))
    }

    pub fn is_browser(&self) -> bool {
        BROWSERS.contains(&self.stem().as_str())
    }
}

#[cfg(any(windows, test))]
const OWNERS_LIMIT: usize = 64;

#[derive(Default)]
#[cfg(any(windows, test))]
pub struct Owners(VecDeque<String>);

#[cfg(any(windows, test))]
impl Owners {
    pub fn remember(&mut self, path: String) {
        self.0.retain(|known| !known.eq_ignore_ascii_case(&path));
        if self.0.len() >= OWNERS_LIMIT {
            self.0.pop_front();
        }
        self.0.push_back(path);
    }

    pub fn has(&self, path: &str) -> bool {
        self.0.iter().any(|known| known.eq_ignore_ascii_case(path))
    }
}

#[cfg(any(windows, test))]
pub fn is_same_program(target: Option<String>, other: Option<String>) -> bool {
    target
        .zip(other)
        .is_some_and(|(target, other)| target.eq_ignore_ascii_case(&other))
}

#[cfg(any(windows, test))]
pub fn reach_of(target: Option<bool>, own: Option<bool>) -> Reach {
    match (target, own) {
        (_, Some(true)) | (Some(false), _) => Reach::Open,
        (Some(true), _) => Reach::Elevated,
        (None, _) => Reach::Unsure,
    }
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
const COPY_WITH_SHIFT_C: [&str; 7] = [
    "alacritty.exe",
    "ghostty.exe",
    "hyper.exe",
    "tabby.exe",
    "termius.exe",
    "warp.exe",
    "wezterm-gui.exe",
];

#[cfg(any(windows, test))]
fn keys_for(class: &str, path: &str) -> CopyKeys {
    let name = path
        .rsplit(['\\', '/'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase();
    if class == CONSOLE_CLASS || COPY_WITH_INSERT.contains(&name.as_str()) {
        CopyKeys::CtrlInsert
    } else if COPY_WITH_SHIFT_C.contains(&name.as_str()) {
        CopyKeys::CtrlShiftC
    } else {
        CopyKeys::Standard
    }
}

pub fn copy_keys(program: &Program) -> CopyKeys {
    #[cfg(any(windows, test))]
    return keys_for(&program.class, &program.path);
    #[cfg(not(any(windows, test)))]
    {
        let _ = program;
        CopyKeys::Standard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_process_counts_as_the_same_program_only_when_both_paths_are_known() {
        let reader = || Some(r"C:\Reader\Reader.exe".to_string());
        assert!(is_same_program(
            reader(),
            Some(r"c:\reader\READER.EXE".to_string())
        ));
        assert!(!is_same_program(
            reader(),
            Some(r"C:\Vault\Vault.exe".to_string())
        ));
        assert!(!is_same_program(None, None));
    }

    #[test]
    fn a_terminal_is_never_sent_the_keys_that_interrupt_a_command() {
        for path in [
            r"C:\Program Files\WindowsApps\Microsoft.WindowsTerminal_1.22\WindowsTerminal.exe",
            r"C:\Program Files\Git\usr\bin\mintty.exe",
            r"C:\Program Files\PuTTY\PUTTY.EXE",
        ] {
            assert_eq!(
                keys_for("Some.Window", path),
                CopyKeys::CtrlInsert,
                "{path}"
            );
        }
        for path in [
            r"C:\Program Files\Alacritty\alacritty.exe",
            r"C:\Program Files\WezTerm\wezterm-gui.exe",
        ] {
            assert_eq!(
                keys_for("Window Class", path),
                CopyKeys::CtrlShiftC,
                "{path}"
            );
        }
    }

    #[test]
    fn a_program_that_left_an_owner_is_known_by_its_whole_path() {
        let mut owners = Owners::default();
        owners.remember(r"C:\Reader\Reader.exe".to_string());
        assert!(owners.has(r"c:\reader\READER.EXE"));
        assert!(!owners.has(r"D:\Portable\Reader.exe"));
        assert!(!owners.has("Reader.exe"));
    }

    #[test]
    fn only_the_programs_that_left_an_owner_most_recently_are_remembered() {
        let path = |index: usize| format!(r"C:\Programs\{index}.exe");
        let mut owners = Owners::default();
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
        assert_eq!(
            keys_for("ConsoleWindowClass", r"C:\Windows\System32\cmd.exe"),
            CopyKeys::CtrlInsert
        );
        assert_eq!(keys_for("ConsoleWindowClass", ""), CopyKeys::CtrlInsert);
    }

    #[test]
    fn other_programs_are_copied_from_as_before() {
        for path in [
            r"C:\Windows\explorer.exe",
            r"C:\Program Files\Microsoft VS Code\Code.exe",
            "",
        ] {
            assert_eq!(
                keys_for("Chrome_WidgetWin_1", path),
                CopyKeys::Standard,
                "{path}"
            );
        }
    }

    #[test]
    fn password_managers_and_browsers_are_told_by_their_file_name() {
        let program = |path: &str| Program {
            path: path.to_string(),
            class: String::new(),
        };
        assert!(program(r"C:\Apps\KeePassXC.exe").keeps_secrets());
        assert!(program("/Applications/1Password 7.app/").keeps_secrets());
        assert!(!program(r"C:\Apps\Code.exe").keeps_secrets());
        assert!(!program(r"C:\bitwarden\notes.exe").keeps_secrets());
        assert!(program(r"C:\Apps\msedge.EXE").is_browser());
        assert!(!program(r"C:\Apps\chromedriver.exe").is_browser());
    }
}
