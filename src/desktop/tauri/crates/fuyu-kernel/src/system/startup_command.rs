use std::{
    ffi::OsStr,
    path::{Path, PathBuf},
    sync::OnceLock,
};

use fuyu_base::user_error::UserError;

pub const AUTOSTART_ARG: &str = "--autostart";
const MAX_COMMAND_LENGTH: usize = 260;

#[derive(Debug, PartialEq, Eq)]
pub struct RunCommand {
    pub exe: PathBuf,
    pub autostart: bool,
}

pub fn launched_at_startup() -> bool {
    static AUTOSTART: OnceLock<bool> = OnceLock::new();
    *AUTOSTART.get_or_init(|| has_autostart_arg(std::env::args_os().skip(1)))
}

pub fn has_autostart_arg<I, S>(args: I) -> bool
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    args.into_iter().any(|arg| arg.as_ref() == AUTOSTART_ARG)
}

pub fn command_for(exe: &Path) -> String {
    format!("\"{}\" {AUTOSTART_ARG}", exe.display())
}

pub fn check_length(command: &str) -> Result<(), UserError> {
    if command.encode_utf16().count() <= MAX_COMMAND_LENGTH {
        return Ok(());
    }
    Err(UserError::new(
        "startup.pathTooLong",
        "Fuyu's folder path is too long, so Windows won't start it when you sign in. Install Fuyu in a folder with a shorter path, then turn this on again.",
    ))
}

pub fn parse(value: &str) -> Option<RunCommand> {
    let value = value.trim();
    let (exe, rest) = if let Some(quoted) = value.strip_prefix('"') {
        let end = quoted.find('"')?;
        (&quoted[..end], &quoted[end + 1..])
    } else {
        let lower = value.to_ascii_lowercase();
        match lower.find(".exe").map(|index| index + ".exe".len()) {
            Some(end) if value[end..].is_empty() || value[end..].starts_with(char::is_whitespace) => (&value[..end], &value[end..]),
            _ => (value, ""),
        }
    };
    let exe = exe.trim();
    if exe.is_empty() {
        return None;
    }
    Some(RunCommand { exe: PathBuf::from(exe), autostart: has_autostart_arg(rest.split_whitespace()) })
}

pub fn disabled_in_task_manager_error() -> UserError {
    UserError::new(
        "startup.disabledByUser",
        "Launch at startup was turned off in Task Manager. Turn Fuyu back on under Startup apps there.",
    )
}

pub fn state(stored: Option<&str>, disabled_in_task_manager: bool) -> Result<bool, UserError> {
    let Some(command) = stored else {
        return Ok(false);
    };
    check_length(command)?;
    if disabled_in_task_manager {
        return Err(disabled_in_task_manager_error());
    }
    Ok(true)
}

pub fn disabled_in_task_manager(approved: &[u8]) -> bool {
    approved.first().is_some_and(|flag| flag & 1 == 1)
}

pub fn repaired(stored: &str, current_exe: &Path, exists: impl Fn(&Path) -> bool) -> Option<String> {
    let command = parse(stored)?;
    let same_exe = command.exe.to_string_lossy().eq_ignore_ascii_case(&current_exe.to_string_lossy());
    let stale = !same_exe && !exists(&command.exe);
    let legacy = same_exe && !command.autostart;
    if !stale && !legacy {
        return None;
    }
    Some(command_for(current_exe)).filter(|next| check_length(next).is_ok() && next != stored)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn autostart_is_read_only_from_its_own_argument() {
        assert!(has_autostart_arg(["--autostart"]));
        assert!(has_autostart_arg(["--warp", "--autostart"]));
        assert!(!has_autostart_arg(["--autostart=1"]));
        assert!(!has_autostart_arg(Vec::<String>::new()));
    }

    #[test]
    fn new_and_legacy_values_are_both_parsed() {
        let exe = PathBuf::from(r"C:\Program Files\Fuyu\fuyu.exe");
        assert_eq!(parse(&command_for(&exe)), Some(RunCommand { exe: exe.clone(), autostart: true }));
        assert_eq!(parse(r#""C:\Program Files\Fuyu\fuyu.exe""#), Some(RunCommand { exe: exe.clone(), autostart: false }));
        assert_eq!(parse(r"C:\Program Files\Fuyu\fuyu.exe --autostart"), Some(RunCommand { exe: exe.clone(), autostart: true }));
        assert_eq!(parse(r"C:\Program Files\Fuyu\FUYU.EXE"), Some(RunCommand { exe: PathBuf::from(r"C:\Program Files\Fuyu\FUYU.EXE"), autostart: false }));
        assert_eq!(parse("  "), None);
        assert_eq!(parse("\"unterminated"), None);
    }

    #[test]
    fn odd_first_byte_means_disabled_in_task_manager() {
        assert!(disabled_in_task_manager(&[3, 0, 0, 0, 1, 2]));
        assert!(disabled_in_task_manager(&[7]));
        assert!(!disabled_in_task_manager(&[2, 0, 0]));
        assert!(!disabled_in_task_manager(&[6]));
        assert!(!disabled_in_task_manager(&[]));
    }

    #[test]
    fn only_a_missing_exe_or_a_legacy_value_is_rewritten() {
        let current = PathBuf::from(r"D:\Apps\Fuyu\fuyu.exe");
        let moved = r#""C:\Old\fuyu.exe" --autostart"#;
        assert_eq!(repaired(moved, &current, |_| false).as_deref(), Some(r#""D:\Apps\Fuyu\fuyu.exe" --autostart"#));
        assert_eq!(repaired(moved, &current, |_| true), None);
        assert_eq!(repaired(r#""d:\apps\fuyu\FUYU.exe""#, &current, |_| true).as_deref(), Some(r#""D:\Apps\Fuyu\fuyu.exe" --autostart"#));
        assert_eq!(repaired(&command_for(&current), &current, |_| true), None);
        assert_eq!(repaired("", &current, |_| false), None);
    }

    #[test]
    fn a_command_longer_than_max_path_is_refused() {
        let long = PathBuf::from(format!(r"C:\{}\fuyu.exe", "a".repeat(250)));
        assert_eq!(repaired(r#""C:\Old\fuyu.exe""#, &long, |_| false), None);
    }

    fn exe_with_command_length(units: usize, filler: char) -> PathBuf {
        let fixed = command_for(Path::new(r"C:\\fuyu.exe")).len();
        PathBuf::from(format!(r"C:\{}\fuyu.exe", filler.to_string().repeat((units - fixed) / filler.len_utf16())))
    }

    #[test]
    fn a_command_windows_would_ignore_is_explained_instead_of_accepted() {
        assert!(check_length(&command_for(&exe_with_command_length(260, 'a'))).is_ok());
        assert!(check_length(&command_for(&exe_with_command_length(260, '浮'))).is_ok());
        let error = check_length(&command_for(&exe_with_command_length(261, 'a'))).expect_err("one too many");
        assert_eq!(error.code(), "startup.pathTooLong");
        assert!(check_length(&command_for(&exe_with_command_length(262, '🏝'))).is_err());
    }

    #[test]
    fn a_stored_command_only_counts_as_on_when_windows_will_run_it() {
        let code = |stored: Option<&str>, disabled: bool| state(stored, disabled).map_err(|error| error.code().to_string());
        let short = command_for(Path::new(r"C:\Fuyu\fuyu.exe"));
        let long = command_for(&exe_with_command_length(300, 'a'));
        assert_eq!(code(None, false), Ok(false));
        assert_eq!(code(None, true), Ok(false));
        assert_eq!(code(Some(&short), false), Ok(true));
        assert_eq!(code(Some(&short), true), Err("startup.disabledByUser".to_string()));
        assert_eq!(code(Some(&long), false), Err("startup.pathTooLong".to_string()));
        assert_eq!(code(Some(&long), true), Err("startup.pathTooLong".to_string()));
    }
}
