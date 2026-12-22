use fuyu_base::user_error::UserError;
use plugin_base::node_trust::program_to_run;
use std::{
    env,
    ffi::OsStr,
    fs,
    path::{Path, PathBuf},
};
#[cfg(unix)]
use std::{
    ffi::OsString,
    io::Read,
    process::{Command, Stdio},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

#[cfg(windows)]
pub const EXE_NAME: &str = "cc-connect.exe";
#[cfg(not(windows))]
pub const EXE_NAME: &str = "cc-connect";
pub const FOLDER: &str = "cc-connect";
#[cfg(windows)]
const PATH_NAMES: [&str; 2] = [EXE_NAME, "cc-connect.cmd"];
#[cfg(not(windows))]
const PATH_NAMES: [&str; 1] = [EXE_NAME];

#[cfg(unix)]
const SHELL_TIMEOUT: Duration = Duration::from_secs(2);
#[cfg(any(unix, test))]
const PATH_MARKER: &str = "__FUYU_CC_PATH__";

pub fn find(setting: Option<&str>, app_dir: Option<&Path>) -> Result<Option<(PathBuf, &'static str)>, UserError> {
    if let Some(path) = setting.map(str::trim).filter(|path| !path.is_empty()) {
        let home = crate::system::windows_home_dir().ok();
        let path = resolve_setting_path(path, home.as_deref());
        if is_network_path(&path) {
            return Err(UserError::new("ccConnect.networkPath", format!("cc-connect has to be on this computer, not at {}", path.display())).arg("path", path.display().to_string()));
        }
        return if path.is_file() {
            Ok(Some((path, "setting")))
        } else {
            Err(UserError::new("ccConnect.notAt", format!("cc-connect is not at {}", path.display())).arg("path", path.display().to_string()))
        };
    }
    match find_unset(app_dir) {
        (None, Some(skipped)) => {
            let path = skipped.display().to_string();
            Err(UserError::new("ccConnect.untrusted", format!("{path} was not used: it or its folder belongs to someone else, or other users can change it.")).arg("path", path))
        }
        (found, _) => Ok(found),
    }
}

pub fn find_unset(app_dir: Option<&Path>) -> (Option<(PathBuf, &'static str)>, Option<PathBuf>) {
    let running = fuyu_platform::platform::process::running_executable(&[EXE_NAME]).map(PathBuf::from);
    let on_path = env::var_os("PATH").map(|paths| on_path(&paths, Path::is_file)).unwrap_or_default();
    let mut skipped = None;
    let mut trusted = |candidates: Vec<PathBuf>| first_trusted(candidates, &mut skipped, |path| program_to_run(path, user_id()));
    let found = trusted(running.into_iter().collect())
        .map(|path| (path, "running"))
        .or_else(|| trusted(on_path).map(|path| (path, "path")))
        .or_else(|| app_dir.and_then(|dir| in_folder(&dir.join(FOLDER))).map(|path| (path, "downloaded")))
        .or_else(|| trusted(installed_exes()).map(|path| (path, "installed")));
    (found, skipped)
}

#[cfg(target_os = "macos")]
fn user_id() -> u32 {
    fuyu_platform::macos::process::user_id()
}

#[cfg(not(target_os = "macos"))]
fn user_id() -> u32 {
    0
}

fn first_trusted(candidates: Vec<PathBuf>, skipped: &mut Option<PathBuf>, trust: impl Fn(&Path) -> Option<PathBuf>) -> Option<PathBuf> {
    candidates.into_iter().find_map(|path| {
        let chosen = trust(&path);
        if chosen.is_none() && skipped.is_none() {
            *skipped = Some(path);
        }
        chosen
    })
}

pub fn is_network_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    let local_verbatim = text.strip_prefix("\\\\?\\").is_some_and(|rest| rest.as_bytes().get(1) == Some(&b':') && rest.as_bytes().first().is_some_and(u8::is_ascii_alphabetic));
    (!local_verbatim && text.starts_with("\\\\")) || text.starts_with("//") || text.starts_with("\\/") || text.starts_with("/\\")
}

fn resolve_setting_path(raw: &str, home: Option<&Path>) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    if !cfg!(windows) {
        if trimmed == "~" {
            if let Some(home) = home {
                return home.to_path_buf();
            }
        } else if let Some(rest) = trimmed.strip_prefix("~/") {
            if let Some(home) = home {
                return home.join(rest);
            }
        }
    }
    PathBuf::from(trimmed)
}

fn on_path(paths: &OsStr, is_file: impl Fn(&Path) -> bool) -> Vec<PathBuf> {
    env::split_paths(paths)
        .flat_map(|dir| PATH_NAMES.map(|name| dir.join(name)))
        .filter(|path| is_file(path))
        .collect()
}

#[cfg(windows)]
fn installed_exes() -> Vec<PathBuf> {
    install_roots(|name| env::var_os(name)).iter().filter_map(|root| in_folder(&root.join(FOLDER))).collect()
}

#[cfg(not(windows))]
fn installed_exes() -> Vec<PathBuf> {
    let home = crate::system::windows_home_dir().ok();
    unix_install_dirs(home.as_deref(), login_shell_path())
        .into_iter()
        .map(|dir| dir.join(EXE_NAME))
        .filter(|exe| exe.is_file())
        .collect()
}

#[cfg(any(windows, test))]
fn install_roots(var: impl Fn(&str) -> Option<std::ffi::OsString>) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = Vec::new();
    let found = ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"].into_iter().filter_map(&var).map(PathBuf::from);
    for root in found.chain(var("LOCALAPPDATA").map(|local| PathBuf::from(local).join("Programs"))) {
        if root.is_absolute() && !roots.contains(&root) {
            roots.push(root);
        }
    }
    roots
}

#[cfg(any(unix, test))]
fn unix_install_dirs(home: Option<&Path>, shell_dirs: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    let mut push = |dir: PathBuf| {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };
    if let Some(home) = home {
        push(home.join(".local").join("bin"));
    }
    for usual in ["/opt/homebrew/bin", "/usr/local/bin"] {
        push(PathBuf::from(usual));
    }
    if let Some(home) = home {
        push(home.join(".npm-global").join("bin"));
        push(home.join(".bun").join("bin"));
    }
    for dir in shell_dirs {
        push(dir.clone());
    }
    dirs
}

#[cfg(unix)]
pub fn child_path() -> OsString {
    let own = env::var_os("PATH");
    let home = crate::system::windows_home_dir().ok();
    compose_child_path(own.as_deref(), home.as_deref(), login_shell_path())
}

#[cfg(unix)]
fn compose_child_path(own: Option<&OsStr>, home: Option<&Path>, shell_dirs: &[PathBuf]) -> OsString {
    let mut dirs: Vec<PathBuf> = own.map(|paths| env::split_paths(paths).collect()).unwrap_or_default();
    for dir in unix_install_dirs(home, shell_dirs) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }
    env::join_paths(&dirs).unwrap_or_else(|_| own.map(OsStr::to_os_string).unwrap_or_default())
}

#[cfg(unix)]
fn login_shell_path() -> &'static [PathBuf] {
    static PATH: OnceLock<Vec<PathBuf>> = OnceLock::new();
    PATH.get_or_init(|| {
        let shell = env::var("SHELL").ok().filter(|shell| shell.starts_with('/')).unwrap_or_else(|| "/bin/zsh".into());
        read_shell_path(&shell).map(|path| env::split_paths(&path).collect()).unwrap_or_default()
    })
}

#[cfg(unix)]
fn read_shell_path(shell: &str) -> Option<String> {
    use std::os::unix::process::CommandExt;
    let mut command = Command::new(shell);
    command
        .args(["-ilc", &format!("printf '{PATH_MARKER}%s{PATH_MARKER}' \"$PATH\"")])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut child = command.spawn().ok()?;
    let job = fuyu_platform::platform::job::Job::new().ok()?;
    let _ = job.assign(&child);
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if started.elapsed() < SHELL_TIMEOUT => thread::sleep(Duration::from_millis(20)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                drop(job);
                return None;
            }
        }
    }
    let mut output = String::new();
    child.stdout.take()?.read_to_string(&mut output).ok()?;
    between_markers(&output)
}

#[cfg(any(unix, test))]
fn between_markers(output: &str) -> Option<String> {
    let start = output.find(PATH_MARKER)? + PATH_MARKER.len();
    let length = output[start..].find(PATH_MARKER)?;
    Some(output[start..start + length].to_string()).filter(|path| !path.is_empty())
}

fn in_folder(folder: &Path) -> Option<PathBuf> {
    let direct = folder.join(EXE_NAME);
    if direct.is_file() {
        return Some(direct);
    }
    fs::read_dir(folder)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.path().join(EXE_NAME))
        .filter_map(|exe| {
            let meta = exe.metadata().ok().filter(fs::Metadata::is_file)?;
            Some((meta.modified().ok()?, exe))
        })
        .max_by_key(|(modified, _)| *modified)
        .map(|(_, exe)| exe)
}

#[cfg(test)]
mod tests {
    use super::{between_markers, find, first_trusted, in_folder, install_roots, is_network_path, on_path, resolve_setting_path, unix_install_dirs, EXE_NAME};
    use std::{
        ffi::OsString,
        fs,
        path::{Path, PathBuf},
        thread,
        time::Duration,
    };

    #[test]
    fn a_program_others_can_change_is_passed_over_for_the_next_one() {
        let mine = |path: &Path| path.starts_with("mine").then(|| path.to_path_buf());
        let mut skipped = None;
        let candidates = ["shared/a", "shared/b", "mine/c"].map(PathBuf::from).to_vec();
        assert_eq!(first_trusted(candidates, &mut skipped, mine).as_deref(), Some(Path::new("mine/c")));
        assert_eq!(skipped.as_deref(), Some(Path::new("shared/a")), "the first one passed over is named");
        assert_eq!(first_trusted(vec![PathBuf::from("shared/d")], &mut skipped, mine), None);
    }

    #[test]
    fn a_path_on_a_network_share_is_refused() {
        for shared in [r"\\server\share\cc.exe", "//server/share/cc", r"\\?\UNC\server\share\cc.exe", r"\\.\pipe\x"] {
            assert!(is_network_path(Path::new(shared)), "{shared}");
        }
        for local in [r"C:\tools\cc-connect.exe", "/usr/local/bin/cc-connect", r"\\?\C:\tools\cc-connect.exe", "cc-connect"] {
            assert!(!is_network_path(Path::new(local)), "{local}");
        }
        assert_eq!(find(Some(r"\\server\share\cc.exe"), None).unwrap_err().code(), "ccConnect.networkPath");
    }

    #[test]
    #[cfg(windows)]
    fn the_first_folder_on_path_wins_and_an_exe_before_a_shim() {
        let paths = OsString::from(r"C:\a;C:\npm;C:\b");
        let have = |path: &Path| [r"C:\npm\cc-connect.cmd", r"C:\b\cc-connect.exe"].iter().any(|have| Path::new(have) == path);
        assert_eq!(on_path(&paths, have), [Path::new(r"C:\npm\cc-connect.cmd"), Path::new(r"C:\b\cc-connect.exe")]);
        let both = |path: &Path| path.starts_with(r"C:\npm");
        assert_eq!(on_path(&paths, both)[0], Path::new(r"C:\npm\cc-connect.exe"));
        assert!(on_path(&paths, |_| false).is_empty());
        assert_eq!(resolve_setting_path(r#""C:\tools\cc-connect.exe""#, None), PathBuf::from(r"C:\tools\cc-connect.exe"));
    }

    #[test]
    #[cfg(unix)]
    fn the_first_folder_on_unix_path_wins_and_tilde_expands_for_settings() {
        let paths = OsString::from("/a:/opt/homebrew/bin:/b");
        let have = |path: &Path| [Path::new("/opt/homebrew/bin/cc-connect"), Path::new("/b/cc-connect")].contains(&path);
        assert_eq!(on_path(&paths, have), [Path::new("/opt/homebrew/bin/cc-connect"), Path::new("/b/cc-connect")]);
        assert!(on_path(&paths, |_| false).is_empty());
        assert_eq!(resolve_setting_path("\"~/bin/cc-connect\"", Some(Path::new("/Users/me"))), PathBuf::from("/Users/me/bin/cc-connect"));
        let joined = super::compose_child_path(Some(OsString::from("/usr/bin:/opt/homebrew/bin").as_os_str()), Some(Path::new("/Users/me")), &[]);
        let split: Vec<PathBuf> = std::env::split_paths(&joined).collect();
        assert_eq!(&split[..4], [PathBuf::from("/usr/bin"), PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/Users/me/.local/bin"), PathBuf::from("/usr/local/bin")]);
    }

    #[test]
    fn installers_folders_and_unix_bin_dirs_stay_ordered_without_duplicates() {
        let base = if cfg!(windows) { "C:/" } else { "/c/" };
        let at = |rest: &str| PathBuf::from(format!("{base}{rest}"));
        let system = |name: &str| match name {
            "ProgramFiles" | "ProgramW6432" => Some(at("Program Files").into_os_string()),
            "ProgramFiles(x86)" => Some(at("Program Files (x86)").into_os_string()),
            "LOCALAPPDATA" => Some(at("Users/me/AppData/Local").into_os_string()),
            _ => None,
        };
        assert_eq!(install_roots(system), [at("Program Files"), at("Program Files (x86)"), at("Users/me/AppData/Local").join("Programs")]);
        assert!(install_roots(|_| None).is_empty(), "no guessed drive letters such as D:\\Program Files");
        assert!(install_roots(|_| Some(OsString::from("relative"))).is_empty());
        let dirs = unix_install_dirs(Some(Path::new("/Users/me")), &[PathBuf::from("/opt/homebrew/bin"), PathBuf::from("/Users/me/.nvm/versions/node/v22.0.0/bin")]);
        assert_eq!(
            dirs,
            [
                PathBuf::from("/Users/me/.local/bin"),
                PathBuf::from("/opt/homebrew/bin"),
                PathBuf::from("/usr/local/bin"),
                PathBuf::from("/Users/me/.npm-global/bin"),
                PathBuf::from("/Users/me/.bun/bin"),
                PathBuf::from("/Users/me/.nvm/versions/node/v22.0.0/bin"),
            ]
        );
        assert_eq!(between_markers("motd\n__FUYU_CC_PATH__/a:/b__FUYU_CC_PATH__\n").as_deref(), Some("/a:/b"));
        assert_eq!(between_markers("__FUYU_CC_PATH____FUYU_CC_PATH__"), None);
    }

    #[test]
    fn the_exe_in_the_folder_else_the_newest_version_folder() {
        let folder = std::env::temp_dir().join(format!("fuyu-cc-connect-locate-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(in_folder(&folder), None);
        for version in ["v1.4.0", "v1.5.0"] {
            fs::create_dir_all(folder.join(version)).unwrap();
            fs::write(folder.join(version).join(EXE_NAME), b"").unwrap();
            thread::sleep(Duration::from_millis(20));
        }
        fs::create_dir_all(folder.join("logs")).unwrap();
        assert_eq!(in_folder(&folder), Some(folder.join("v1.5.0").join(EXE_NAME)));
        fs::write(folder.join(EXE_NAME), b"").unwrap();
        assert_eq!(in_folder(&folder), Some(folder.join(EXE_NAME)));
        let _ = fs::remove_dir_all(&folder);
    }
}
