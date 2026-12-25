use std::{
    io,
    path::{Path, PathBuf},
    sync::Arc,
};

use app_shell_settings::{AtLogin, LoginItem};

use crate::{
    places,
    start::{AUTOSTART, Why},
};

mod plist;

#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(test)]
mod tests;

use self::plist::MacAutostart;

const RELEASE_NAME: &str = "com.tixxin.fuyu";
const RELEASE_VALUE: &str = "Fuyu";
const MAX_WINDOWS_COMMAND_UTF16: usize = 260;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Standing {
    Off,
    On,
    Blocked,
    Elsewhere(PathBuf),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Run,
    Approved,
}

pub(crate) trait Registry: Send + Sync {
    fn read_string(&self, key: Key, name: &str) -> io::Result<Option<String>>;
    fn read_bytes(&self, key: Key, name: &str) -> io::Result<Option<Vec<u8>>>;
    fn write_string(&self, key: Key, name: &str, value: &str) -> io::Result<()>;
    fn delete(&self, key: Key, name: &str) -> io::Result<()>;
}

type PathCheck = Box<dyn Fn(&Path) -> bool + Send + Sync>;
type EnvLookup = Box<dyn Fn(&str) -> Option<String> + Send + Sync>;

pub struct Autostart {
    backend: Backend,
}

enum Backend {
    Windows(WinAutostart),
    #[cfg_attr(windows, allow(dead_code))]
    LaunchAgent(MacAutostart),
}

struct WinAutostart {
    exe: PathBuf,
    name: String,
    store: Box<dyn Registry>,
    exists: PathCheck,
    env: EnvLookup,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct RunCommand {
    pub exe: PathBuf,
    pub autostart: bool,
}

pub fn is_looked_after(why: Why, beside_the_installed: bool) -> bool {
    matches!(why, Why::Asked | Why::Restarted) && !beside_the_installed
}

pub fn mend_later() {
    let mend = || match Autostart::system().and_then(|autostart| autostart.repair()) {
        Ok(true) => log::info!("opening at login points at this program again"),
        Ok(false) => {}
        Err(error) => log::warn!("opening at login could not be looked after: {error}"),
    };
    if let Err(error) = std::thread::Builder::new().name("login item".into()).spawn(mend) {
        log::warn!("opening at login is not looked after: {error}");
    }
}

pub fn offered(beside_the_installed: bool) -> Option<Arc<dyn LoginItem>> {
    if beside_the_installed {
        return None;
    }
    match Autostart::system() {
        Ok(autostart) => Some(Arc::new(autostart)),
        Err(error) => {
            log::warn!("opening at login cannot be offered: {error}");
            None
        }
    }
}

impl LoginItem for Autostart {
    fn now(&self) -> Option<AtLogin> {
        match self.standing() {
            Ok(Standing::Off) => Some(AtLogin::Off),
            Ok(Standing::On) => Some(AtLogin::On),
            Ok(Standing::Blocked) => Some(AtLogin::Blocked),
            Ok(Standing::Elsewhere(_)) => Some(AtLogin::Elsewhere),
            Err(error) => {
                log::warn!("whether Fuyu opens at login is not known: {error}");
                None
            }
        }
    }

    fn set(&self, on: bool) -> Result<(), String> {
        let standing = Self::set(self, on).map_err(|error| error.to_string())?;
        let is_kept = if on { standing == Standing::On } else { !matches!(standing, Standing::On | Standing::Blocked) };
        if !is_kept {
            return Err(format!("the system did not keep it: {standing:?}"));
        }
        Ok(())
    }
}

impl Autostart {
    pub fn system() -> io::Result<Self> {
        let exe = std::env::current_exe()?;
        #[cfg(windows)]
        {
            Ok(Self::windows(
                exe,
                places::NAME,
                Box::new(win::WindowsRegistry::current_user()),
            ))
        }
        #[cfg(target_os = "macos")]
        {
            let dir = mac::agents_dir()?;
            Ok(Self::launch_agent(exe, places::NAME, dir))
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
            let _ = exe;
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "autostart is only supported on Windows and macOS",
            ))
        }
    }

    pub(crate) fn windows(exe: PathBuf, identity: &str, store: Box<dyn Registry>) -> Self {
        Self::windows_with(
            exe,
            identity,
            store,
            Box::new(Path::exists),
            Box::new(|name| std::env::var(name).ok()),
        )
    }

    pub(crate) fn windows_with(
        exe: PathBuf,
        identity: &str,
        store: Box<dyn Registry>,
        exists: PathCheck,
        env: EnvLookup,
    ) -> Self {
        Self {
            backend: Backend::Windows(WinAutostart {
                exe,
                name: value_name(identity),
                store,
                exists,
                env,
            }),
        }
    }

    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn launch_agent(exe: PathBuf, identity: &str, dir: PathBuf) -> Self {
        Self::launch_agent_with(exe, identity, dir, Box::new(Path::exists))
    }

    #[cfg_attr(windows, allow(dead_code))]
    pub(crate) fn launch_agent_with(
        exe: PathBuf,
        identity: &str,
        dir: PathBuf,
        exists: PathCheck,
    ) -> Self {
        Self {
            backend: Backend::LaunchAgent(MacAutostart::new(exe, identity, dir, exists)),
        }
    }

    pub fn standing(&self) -> io::Result<Standing> {
        match &self.backend {
            Backend::Windows(win) => win.standing(),
            Backend::LaunchAgent(mac) => mac.standing(),
        }
    }

    pub fn set(&self, on: bool) -> io::Result<Standing> {
        match &self.backend {
            Backend::Windows(win) => win.set(on),
            Backend::LaunchAgent(mac) => mac.set(on),
        }
    }

    pub fn repair(&self) -> io::Result<bool> {
        match &self.backend {
            Backend::Windows(win) => win.repair(),
            Backend::LaunchAgent(mac) => mac.repair(),
        }
    }
}

impl WinAutostart {
    fn standing(&self) -> io::Result<Standing> {
        let Some(raw) = self.store.read_string(Key::Run, &self.name)? else {
            return Ok(Standing::Off);
        };
        let Some(parsed) = parse_windows_command(&raw, self.env.as_ref()) else {
            return Ok(Standing::Off);
        };
        if same_windows_path(&parsed.exe, &self.exe) {
            if self.is_blocked()? {
                Ok(Standing::Blocked)
            } else {
                Ok(Standing::On)
            }
        } else {
            Ok(Standing::Elsewhere(parsed.exe))
        }
    }

    fn set(&self, on: bool) -> io::Result<Standing> {
        if on {
            let command = format_windows_command(&self.exe)?;
            self.store.write_string(Key::Run, &self.name, &command)?;
            if self.is_blocked()? {
                self.store.delete(Key::Approved, &self.name)?;
            }
            let verified = self.standing()?;
            if verified == Standing::On {
                let confirmed = self
                    .store
                    .read_string(Key::Run, &self.name)?
                    .and_then(|raw| parse_windows_command(&raw, self.env.as_ref()))
                    .is_some_and(|parsed| {
                        parsed.autostart && same_windows_path(&parsed.exe, &self.exe)
                    });
                if !confirmed {
                    return Err(io::Error::other("autostart entry did not persist"));
                }
            }
            return Ok(verified);
        }
        if let Some(raw) = self.store.read_string(Key::Run, &self.name)?
            && let Some(parsed) = parse_windows_command(&raw, self.env.as_ref())
        {
            let ours = same_windows_path(&parsed.exe, &self.exe);
            if !ours && (self.exists)(&parsed.exe) {
                return Ok(Standing::Elsewhere(parsed.exe));
            }
            self.store.delete(Key::Run, &self.name)?;
        }
        self.standing()
    }

    fn repair(&self) -> io::Result<bool> {
        let Some(raw) = self.store.read_string(Key::Run, &self.name)? else {
            return Ok(false);
        };
        let Some(parsed) = parse_windows_command(&raw, self.env.as_ref()) else {
            return Ok(false);
        };
        let ours = same_windows_path(&parsed.exe, &self.exe);
        let stale = !ours && !(self.exists)(&parsed.exe);
        let legacy = ours && !parsed.autostart;
        if !stale && !legacy {
            return Ok(false);
        }
        let Ok(next) = format_windows_command(&self.exe) else {
            return Ok(false);
        };
        if next == raw {
            return Ok(false);
        }
        self.store.write_string(Key::Run, &self.name, &next)?;
        Ok(true)
    }

    fn is_blocked(&self) -> io::Result<bool> {
        Ok(self
            .store
            .read_bytes(Key::Approved, &self.name)?
            .is_some_and(|bytes| disabled_in_task_manager(&bytes)))
    }
}

pub(crate) fn value_name(identity: &str) -> String {
    if identity == RELEASE_NAME {
        RELEASE_VALUE.to_owned()
    } else {
        format!("Fuyu Next ({identity})")
    }
}

pub(crate) fn disabled_in_task_manager(approved: &[u8]) -> bool {
    approved.first().is_some_and(|flag| flag & 1 == 1)
}

pub(crate) fn format_windows_command(exe: &Path) -> io::Result<String> {
    let display = exe.to_str().ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidInput,
            "executable path is not valid UTF-8",
        )
    })?;
    if display.is_empty() || display.contains(['"', '\0', '\r', '\n']) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "executable path contains invalid characters",
        ));
    }
    let command = format!("\"{display}\" {AUTOSTART}");
    if command.encode_utf16().count() > MAX_WINDOWS_COMMAND_UTF16 {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "autostart command exceeds 260 UTF-16 characters",
        ));
    }
    Ok(command)
}

pub(crate) fn parse_windows_command(
    raw: &str,
    env: &dyn Fn(&str) -> Option<String>,
) -> Option<RunCommand> {
    let expanded = expand_win_env(raw, env);
    let value = expanded.trim();
    if value.is_empty() {
        return None;
    }
    let (exe, rest) = if let Some(quoted) = value.strip_prefix('"') {
        let end = quoted.find('"')?;
        (&quoted[..end], &quoted[end + 1..])
    } else {
        split_unquoted_windows_command(value)
    };
    let exe = exe.trim();
    if exe.is_empty() {
        return None;
    }
    let autostart = rest.split_whitespace().any(|arg| arg == AUTOSTART);
    Some(RunCommand {
        exe: PathBuf::from(exe),
        autostart,
    })
}

fn split_unquoted_windows_command(value: &str) -> (&str, &str) {
    let lower = value.to_ascii_lowercase();
    let mut offset = 0;
    while let Some(pos) = lower[offset..].find(".exe") {
        let end = offset + pos + 4;
        let rest = &value[end..];
        if rest.is_empty() || rest.starts_with(char::is_whitespace) {
            return (&value[..end], rest);
        }
        offset = end;
    }
    if let Some(split) = find_flag_boundary(value) {
        return (&value[..split], &value[split..]);
    }
    (value, "")
}

fn find_flag_boundary(value: &str) -> Option<usize> {
    let mut in_space = false;
    let mut space_start = 0;
    for (index, ch) in value.char_indices() {
        if ch.is_whitespace() {
            if !in_space {
                in_space = true;
                space_start = index;
            }
        } else {
            if in_space && ch == '-' {
                return Some(space_start);
            }
            in_space = false;
        }
    }
    None
}

pub(crate) fn expand_win_env(raw: &str, env: &dyn Fn(&str) -> Option<String>) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let name = &after[..end];
        if name.is_empty()
            || name.contains(|ch: char| ch.is_whitespace() || matches!(ch, '\\' | '/' | '"'))
        {
            out.push('%');
            rest = after;
        } else if let Some(value) = env(name) {
            out.push_str(&value);
            rest = &after[end + 1..];
        } else {
            out.push('%');
            out.push_str(name);
            out.push('%');
            rest = &after[end + 1..];
        }
    }
    out.push_str(rest);
    out
}

pub(crate) fn same_windows_path(left: &Path, right: &Path) -> bool {
    normalize_windows_path(left) == normalize_windows_path(right)
}

fn normalize_windows_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    let stripped = text
        .strip_prefix(r"\\?\UNC\")
        .map(|rest| format!(r"\\{rest}"))
        .or_else(|| text.strip_prefix(r"\\?\").map(str::to_owned))
        .unwrap_or_else(|| text.into_owned());
    let is_unc = stripped.starts_with(r"\\") || stripped.starts_with("//");
    let body = if is_unc {
        stripped.trim_start_matches(['\\', '/'])
    } else {
        stripped.as_str()
    };
    let mut parts: Vec<String> = Vec::new();
    for part in body.split(['\\', '/']) {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." && parts.len() > usize::from(!is_unc) {
            parts.pop();
        } else {
            parts.push(part.to_lowercase());
        }
    }
    let joined = parts.join(r"\");
    if is_unc {
        format!(r"\\{joined}")
    } else {
        joined
    }
}
