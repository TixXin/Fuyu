use std::{
    io,
    path::{Path, PathBuf},
    sync::{Arc, Mutex, MutexGuard, PoisonError},
};

use app_shell_settings::{AtLogin, LoginItem};

use crate::start::{AUTOSTART, Why};

mod service;

#[cfg(windows)]
mod win;

#[cfg(target_os = "macos")]
mod mac;

#[cfg(test)]
mod tests;

use self::service::{Service, ServiceAutostart};

const RELEASE_NAME: &str = "com.tixxin.fuyu";
const RELEASE_VALUE: &str = "Fuyu";
const NEXT_NAME: &str = "com.tixxin.fuyu-next";
const NEXT_VALUE: &str = "Fuyu Next";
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
    Service(ServiceAutostart),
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
        let is_for_the_user = standing == Standing::Blocked && matches!(self.backend, Backend::Service(_));
        let is_kept = if on { standing == Standing::On || is_for_the_user } else { !matches!(standing, Standing::On | Standing::Blocked) };
        if !is_kept {
            log::warn!("opening at login was set to {on} and is {standing:?}");
            return Err("the system did not keep it".into());
        }
        Ok(())
    }

    fn open_settings(&self) -> bool {
        match &self.backend {
            Backend::Service(service) => {
                service.show_the_switch();
                true
            }
            Backend::Windows(_) => false,
        }
    }
}

impl Autostart {
    pub fn system() -> io::Result<Self> {
        #[cfg(windows)]
        {
            Ok(Self::windows(
                std::env::current_exe()?,
                crate::places::NAME,
                Box::new(win::WindowsRegistry::current_user()),
            ))
        }
        #[cfg(target_os = "macos")]
        {
            Ok(Self::service(Box::new(mac::MainApp)))
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        {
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
            Box::new(|path| path.try_exists().unwrap_or(true)),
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
    pub(crate) fn service(service: Box<dyn Service>) -> Self {
        Self {
            backend: Backend::Service(ServiceAutostart::new(service)),
        }
    }

    pub fn standing(&self) -> io::Result<Standing> {
        match &self.backend {
            Backend::Windows(win) => win.standing(),
            Backend::Service(service) => Ok(service.standing()),
        }
    }

    pub fn set(&self, on: bool) -> io::Result<Standing> {
        match &self.backend {
            Backend::Windows(win) => win.set(on),
            Backend::Service(service) => service.set(on),
        }
    }

    pub fn repair(&self) -> io::Result<bool> {
        match &self.backend {
            Backend::Windows(win) => win.repair(),
            Backend::Service(_) => Ok(false),
        }
    }
}

impl WinAutostart {
    fn commit_guard() -> MutexGuard<'static, ()> {
        static WRITER: Mutex<()> = Mutex::new(());
        WRITER.lock().unwrap_or_else(PoisonError::into_inner)
    }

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
        let _commit = Self::commit_guard();
        if on {
            let command = format_windows_command(&self.exe)?;
            let current = self.store.read_string(Key::Run, &self.name)?;
            let blocked = self.is_blocked()?;
            if current.as_deref() != Some(command.as_str()) {
                self.store.write_string(Key::Run, &self.name, &command)?;
            }
            if blocked {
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
            if !ours && !self.stale_copy(&parsed.exe) {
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
        if !self.needs_repair(&raw) {
            return Ok(false);
        }
        let Ok(next) = format_windows_command(&self.exe) else {
            return Ok(false);
        };
        if next == raw {
            return Ok(false);
        }
        let _commit = Self::commit_guard();
        if self.store.read_string(Key::Run, &self.name)?.as_deref() != Some(raw.as_str())
            || !self.needs_repair(&raw)
        {
            return Ok(false);
        }
        self.store.write_string(Key::Run, &self.name, &next)?;
        Ok(true)
    }

    fn needs_repair(&self, raw: &str) -> bool {
        let expanded = expand_win_env(raw, self.env.as_ref());
        let Some((exe, args)) = windows_command_parts(&expanded) else {
            return false;
        };
        let exe = Path::new(exe);
        if same_windows_path(exe, &self.exe) {
            return args.trim().is_empty();
        }
        matches!(args.trim(), "" | AUTOSTART) && self.stale_copy(exe)
    }

    fn stale_copy(&self, exe: &Path) -> bool {
        let path = normalize_windows_path(exe);
        let absolute = path.starts_with(r"\\")
            || matches!(path.as_bytes(), [b'a'..=b'z', b':', b'\\', ..]);
        absolute
            && !path.contains('%')
            && path.rsplit('\\').next() == normalize_windows_path(&self.exe).rsplit('\\').next()
            && !(self.exists)(exe)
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
    } else if identity == NEXT_NAME {
        NEXT_VALUE.to_owned()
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
    let (exe, rest) = windows_command_parts(&expanded)?;
    let autostart = rest.split_whitespace().any(|arg| arg == AUTOSTART);
    Some(RunCommand {
        exe: PathBuf::from(exe),
        autostart,
    })
}

fn windows_command_parts(expanded: &str) -> Option<(&str, &str)> {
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
    Some((exe, rest))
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
