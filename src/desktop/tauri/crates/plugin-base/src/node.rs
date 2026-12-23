use std::{
    collections::HashSet,
    ffi::OsString,
    fmt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};

use crate::node_trust::vet;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct NodeVersion(pub u32, pub u32, pub u32);

pub const MINIMUM_NODE: NodeVersion = NodeVersion(22, 15, 0);

impl NodeVersion {
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.trim().trim_start_matches('v').split('.');
        let mut next = || parts.next()?.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok();
        Some(Self(next()?, next()?, next()?))
    }

    pub fn permission_flag(self) -> &'static str {
        if (self.0 == 22 && self >= NodeVersion(22, 13, 0)) || self >= NodeVersion(23, 5, 0) {
            "--permission"
        } else {
            "--experimental-permission"
        }
    }

    pub fn has_permission_audit(self) -> bool {
        self >= NodeVersion(26, 9, 0)
    }

    pub fn has_disable_sigusr1(self) -> bool {
        (self.0 == 22 && self >= NodeVersion(22, 14, 0)) || self >= NodeVersion(23, 7, 0)
    }
}

impl fmt::Display for NodeVersion {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unusable {
    Missing,
    Shared,
    Relative,
    TooOld { version: NodeVersion, minimum: NodeVersion },
    Broken(String),
}

impl fmt::Display for Unusable {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing => formatter.write_str("not there"),
            Self::Shared => formatter.write_str("skipped: other users on this computer can change files in this folder"),
            Self::Relative => formatter.write_str("skipped: a relative folder on PATH"),
            Self::TooOld { version, minimum } => write!(formatter, "Node {version} is older than {minimum}"),
            Self::Broken(detail) => formatter.write_str(detail),
        }
    }
}

pub type TriedNode = (PathBuf, Unusable);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundNode {
    pub path: PathBuf,
    pub version: NodeVersion,
}

#[derive(Debug, Clone, Default)]
pub struct NodeSearch {
    pub explicit: Option<PathBuf>,
    pub path_var: Option<OsString>,
    pub home: Option<PathBuf>,
    pub program_files: Option<PathBuf>,
    pub local_app_data: Option<PathBuf>,
    pub app_data: Option<PathBuf>,
    pub nvm_symlink: Option<PathBuf>,
    pub extra: Vec<PathBuf>,
    pub trusted_roots: Vec<PathBuf>,
}

impl NodeSearch {
    pub fn from_env() -> Self {
        let var = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty());
        Self {
            explicit: var("FUYU_NODE").map(PathBuf::from),
            path_var: var("PATH"),
            home: var("HOME").or_else(|| var("USERPROFILE")).map(PathBuf::from),
            program_files: var("ProgramFiles").map(PathBuf::from),
            local_app_data: var("LOCALAPPDATA").map(PathBuf::from),
            app_data: var("APPDATA").map(PathBuf::from),
            nvm_symlink: var("NVM_SYMLINK").map(PathBuf::from),
            extra: Vec::new(),
            trusted_roots: ["USERPROFILE", "LOCALAPPDATA", "APPDATA", "ProgramFiles", "ProgramFiles(x86)", "ProgramW6432"]
                .iter()
                .filter_map(|name| var(name).map(PathBuf::from))
                .filter(|root| root.is_absolute())
                .collect(),
        }
    }

    pub fn candidates(&self, windows: bool) -> Vec<PathBuf> {
        let exe = if windows { "node.exe" } else { "node" };
        let mut list = Vec::new();
        list.extend(self.explicit.clone());
        list.extend(self.extra.iter().cloned());
        if let Some(path) = &self.path_var {
            list.extend(std::env::split_paths(path).filter(|dir| !dir.as_os_str().is_empty()).map(|dir| dir.join(exe)));
        }
        if windows {
            list.extend(self.program_files.as_ref().map(|dir| dir.join("nodejs").join(exe)));
            list.extend(self.local_app_data.as_ref().map(|dir| dir.join("Programs").join("nodejs").join(exe)));
            list.extend(self.nvm_symlink.as_ref().map(|dir| dir.join(exe)));
            list.push(Path::new(NVM_WINDOWS_DEFAULT).join(exe));
            list.extend(self.program_files.as_ref().map(|dir| dir.join("Volta").join(exe)));
            list.extend(self.local_app_data.as_ref().map(|dir| dir.join("Volta").join("bin").join(exe)));
            list.extend(self.app_data.as_ref().map(|dir| dir.join("fnm").join("aliases").join("default").join(exe)));
        } else {
            list.extend(["/opt/homebrew/bin", "/usr/local/bin", "/usr/bin"].iter().map(|dir| Path::new(dir).join(exe)));
            if let Some(home) = &self.home {
                list.push(home.join(".volta/bin").join(exe));
                list.extend(newest_nvm(&home.join(".nvm/versions/node")).map(|dir| dir.join("bin").join(exe)));
                list.push(home.join(".local/share/fnm/aliases/default/bin").join(exe));
                list.push(home.join("Library/Application Support/fnm/aliases/default/bin").join(exe));
                list.push(home.join(".local/bin").join(exe));
            }
        }
        let mut seen = HashSet::new();
        list.retain(|path| seen.insert(path.clone()));
        list
    }
}

const NVM_WINDOWS_DEFAULT: &str = "C:\\nvm4w\\nodejs";

fn newest_nvm(dir: &Path) -> Option<PathBuf> {
    std::fs::read_dir(dir)
        .ok()?
        .filter_map(|entry| entry.ok())
        .filter_map(|entry| Some((NodeVersion::parse(&entry.file_name().to_string_lossy())?, entry.path())))
        .max_by_key(|(version, _)| *version)
        .map(|(_, path)| path)
}

const PROBE_TIMEOUT: Duration = Duration::from_secs(45);

pub fn probe(path: &Path) -> Result<NodeVersion, Unusable> {
    if !path.is_file() {
        return Err(Unusable::Missing);
    }
    let mut command = node_command(path);
    command.arg("--version").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    let mut child = command.spawn().map_err(|error| Unusable::Broken(format!("could not run it: {error}")))?;
    let started = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(status)) => return Err(Unusable::Broken(format!("`--version` exited with {status}"))),
            Ok(None) if started.elapsed() > PROBE_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Unusable::Broken(format!("`--version` did not answer in {} s", PROBE_TIMEOUT.as_secs())));
            }
            Ok(None) => thread::sleep(Duration::from_millis(20)),
            Err(error) => return Err(Unusable::Broken(error.to_string())),
        }
    }
    let mut text = String::new();
    if let Some(mut stdout) = child.stdout.take() {
        let _ = std::io::Read::read_to_string(&mut stdout, &mut text);
    }
    NodeVersion::parse(&text).ok_or_else(|| Unusable::Broken(format!("`--version` printed {:?}", text.trim())))
}

pub(crate) const NODE_ENV_NOT_INHERITED: [&str; 7] = ["NODE_OPTIONS", "NODE_PATH", "NODE_CHANNEL_FD", "NODE_CHANNEL_SERIALIZATION_MODE", "NODE_UNIQUE_ID", "NODE_V8_COVERAGE", "NODE_PRESERVE_SYMLINKS"];

const NODE_USE_ENV_PROXY: &str = "NODE_USE_ENV_PROXY";
const PROXY_ENV: [&str; 4] = ["HTTP_PROXY", "HTTPS_PROXY", "http_proxy", "https_proxy"];

fn proxy_stops_node(value: &str) -> bool {
    let address = value.trim().to_ascii_lowercase();
    let usable = ["http://", "https://"].iter().any(|scheme| address.strip_prefix(scheme).is_some_and(|rest| !rest.is_empty()));
    !value.is_empty() && !usable
}

pub(crate) fn node_command(program: &Path) -> Command {
    let mut command = Command::new(program);
    for name in NODE_ENV_NOT_INHERITED {
        command.env_remove(name);
    }
    if PROXY_ENV.iter().filter_map(std::env::var_os).any(|value| proxy_stops_node(&value.to_string_lossy())) {
        command.env_remove(NODE_USE_ENV_PROXY);
    }
    hide_window(&mut command);
    command
}

#[cfg(windows)]
pub(crate) fn hide_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    command.creation_flags(0x0800_0000);
}

#[cfg(not(windows))]
pub(crate) fn hide_window(_command: &mut Command) {}

pub fn find_node(search: &NodeSearch, minimum: NodeVersion) -> Result<FoundNode, Vec<TriedNode>> {
    let windows = cfg!(windows);
    find_with(&search.candidates(windows), minimum, |path| vet(search, path, windows), probe)
}

pub fn find_with(
    candidates: &[PathBuf],
    minimum: NodeVersion,
    vet: impl Fn(&Path) -> Result<PathBuf, Unusable>,
    probe: impl Fn(&Path) -> Result<NodeVersion, Unusable>,
) -> Result<FoundNode, Vec<TriedNode>> {
    let mut tried = Vec::new();
    let mut seen = HashSet::new();
    for path in candidates {
        let real = std::fs::canonicalize(path).unwrap_or_else(|_| path.clone());
        if !seen.insert(real) {
            continue;
        }
        let runnable = match vet(path) {
            Ok(runnable) => runnable,
            Err(Unusable::Missing) => continue,
            Err(reason) => {
                tried.push((path.clone(), reason));
                continue;
            }
        };
        match probe(&runnable) {
            Ok(version) if version >= minimum => return Ok(FoundNode { path: runnable, version }),
            Ok(version) => tried.push((path.clone(), Unusable::TooOld { version, minimum })),
            Err(Unusable::Missing) => {}
            Err(reason) => tried.push((path.clone(), reason)),
        }
    }
    Err(tried)
}

pub fn describe_failure(tried: &[TriedNode], minimum: NodeVersion) -> String {
    if tried.is_empty() {
        return format!("no Node {minimum} or newer was found");
    }
    let lines: Vec<String> = tried.iter().map(|(path, reason)| format!("{}: {reason}", path.display())).collect();
    format!("no usable Node {minimum} or newer: {}", lines.join("; "))
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{find_with, node_command, proxy_stops_node, NodeSearch, NodeVersion, Unusable, NODE_ENV_NOT_INHERITED, NODE_USE_ENV_PROXY};

    #[test]
    fn versions_parse_from_what_node_prints() {
        assert_eq!(NodeVersion::parse("v22.15.0\n"), Some(NodeVersion(22, 15, 0)));
        assert_eq!(NodeVersion::parse("26.13.1"), Some(NodeVersion(26, 13, 1)));
        assert_eq!(NodeVersion::parse("v24.0.0-nightly2026"), Some(NodeVersion(24, 0, 0)));
        assert_eq!(NodeVersion::parse("node"), None);
        assert!(NodeVersion(22, 14, 9) < NodeVersion(22, 15, 0));
    }

    #[test]
    fn permission_audit_is_only_enabled_once_node_stopped_throwing_in_audit_mode() {
        let has = |major, minor, patch| NodeVersion(major, minor, patch).has_permission_audit();
        assert!(!has(22, 22, 0) && !has(24, 19, 0) && !has(24, 20, 0) && !has(24, 23, 0));
        assert!(!has(25, 7, 0) && !has(25, 8, 0) && !has(25, 9, 0));
        assert!(!has(26, 0, 0) && !has(26, 8, 2));
        assert!(has(26, 9, 0) && has(26, 13, 1) && has(27, 0, 0));
    }

    #[test]
    fn disable_sigusr1_is_enabled_from_node_22_14_and_23_7_onward() {
        let has = |major, minor, patch| NodeVersion(major, minor, patch).has_disable_sigusr1();
        assert!(!has(20, 19, 0) && !has(22, 13, 9) && !has(23, 0, 0) && !has(23, 6, 9));
        assert!(has(22, 14, 0) && has(22, 15, 0) && has(23, 7, 0) && has(24, 0, 0) && has(26, 13, 1));
    }

    #[test]
    fn node_23_before_23_5_uses_the_experimental_permission_flag() {
        assert_eq!(NodeVersion(22, 15, 0).permission_flag(), "--permission");
        assert_eq!(NodeVersion(23, 0, 0).permission_flag(), "--experimental-permission");
        assert_eq!(NodeVersion(23, 4, 9).permission_flag(), "--experimental-permission");
        assert_eq!(NodeVersion(23, 5, 0).permission_flag(), "--permission");
        assert_eq!(NodeVersion(24, 0, 0).permission_flag(), "--permission");
    }

    #[test]
    fn an_explicit_node_comes_first_then_path_then_the_usual_places() {
        let search = NodeSearch {
            explicit: Some(PathBuf::from("/custom/node")),
            path_var: Some(std::env::join_paths(["/a", "/b"]).unwrap()),
            home: Some(PathBuf::from("/home/me")),
            ..NodeSearch::default()
        };
        let list = search.candidates(false);
        assert_eq!(&list[..3], &[PathBuf::from("/custom/node"), PathBuf::from("/a/node"), PathBuf::from("/b/node")]);
        assert!(list.contains(&PathBuf::from("/opt/homebrew/bin/node")));
        assert!(list.contains(&PathBuf::from("/home/me/.volta/bin/node")));
    }

    #[test]
    fn windows_looks_in_program_files_and_the_version_managers() {
        let search = NodeSearch {
            program_files: Some(PathBuf::from("C:/Program Files")),
            local_app_data: Some(PathBuf::from("C:/Users/me/AppData/Local")),
            app_data: Some(PathBuf::from("C:/Users/me/AppData/Roaming")),
            nvm_symlink: Some(PathBuf::from("C:/nvm4w/nodejs")),
            ..NodeSearch::default()
        };
        let list = search.candidates(true);
        assert_eq!(list[0], Path::new("C:/Program Files").join("nodejs").join("node.exe"));
        assert!(list.contains(&Path::new("C:/nvm4w/nodejs").join("node.exe")));
        assert!(list.iter().all(|path| path.ends_with("node.exe")));
    }

    #[test]
    fn windows_finds_volta_and_nvm_installed_after_the_island_started() {
        let search = NodeSearch { program_files: Some(PathBuf::from("C:/Program Files")), ..NodeSearch::default() };
        let list = search.candidates(true);
        assert!(list.contains(&Path::new("C:/Program Files").join("Volta").join("node.exe")), "Volta 1.1+ puts its shim here: {list:?}");
        assert!(list.contains(&Path::new("C:\\nvm4w\\nodejs").join("node.exe")), "nvm-windows' default link, before NVM_SYMLINK reaches the island: {list:?}");
    }

    #[test]
    fn the_first_new_enough_node_wins_and_the_others_are_explained() {
        let candidates: Vec<PathBuf> = ["/old/node", "/broken/node", "/missing/node", "/good/node", "/later/node"].iter().map(PathBuf::from).collect();
        let found = find_with(&candidates, NodeVersion(22, 15, 0), |path| Ok(path.to_path_buf()), |path| match path.to_str() {
            Some("/old/node") => Ok(NodeVersion(20, 1, 0)),
            Some("/broken/node") => Err(Unusable::Broken("could not run it".into())),
            Some("/missing/node") => Err(Unusable::Missing),
            _ => Ok(NodeVersion(26, 0, 0)),
        });
        assert_eq!(found.unwrap().path, PathBuf::from("/good/node"));
        let failed = find_with(&candidates[..3], NodeVersion(22, 15, 0), |path| Ok(path.to_path_buf()), |path| match path.to_str() {
            Some("/old/node") => Ok(NodeVersion(20, 1, 0)),
            Some("/broken/node") => Err(Unusable::Broken("could not run it".into())),
            _ => Err(Unusable::Missing),
        });
        let tried = failed.unwrap_err();
        assert_eq!(tried.len(), 2, "a missing file is not worth reporting");
        assert!(tried[0].1.to_string().contains("older than 22.15.0"));
    }

    #[test]
    fn a_skipped_node_is_never_run_and_says_why() {
        let candidates: Vec<PathBuf> = ["C:/nvm4w/nodejs/node.exe", "C:/Program Files/nodejs/node.exe"].iter().map(PathBuf::from).collect();
        let ran = std::cell::RefCell::new(Vec::new());
        let vet = |path: &Path| if path.starts_with("C:/nvm4w") { Err(Unusable::Shared) } else { Ok(path.to_path_buf()) };
        let found = find_with(&candidates, NodeVersion(22, 15, 0), vet, |path| {
            ran.borrow_mut().push(path.to_path_buf());
            Ok(NodeVersion(26, 0, 0))
        });
        assert_eq!(found.unwrap().path, candidates[1]);
        assert_eq!(*ran.borrow(), vec![candidates[1].clone()]);
        let alone = find_with(&candidates[..1], NodeVersion(22, 15, 0), vet, |_| Ok(NodeVersion(26, 0, 0)));
        assert_eq!(alone.unwrap_err(), vec![(candidates[0].clone(), Unusable::Shared)]);
    }

    #[test]
    fn node_runs_without_the_users_node_options_and_module_paths() {
        let command = node_command(Path::new("node"));
        let mut removed: Vec<String> = command.get_envs().filter(|(_, value)| value.is_none()).map(|(key, _)| key.to_string_lossy().into_owned()).filter(|key| key != NODE_USE_ENV_PROXY).collect();
        removed.sort();
        let mut expected: Vec<&str> = NODE_ENV_NOT_INHERITED.to_vec();
        expected.sort();
        assert_eq!(removed, expected);
        assert!(expected.contains(&"NODE_OPTIONS") && expected.contains(&"NODE_PATH"));
        assert!(command.get_envs().all(|(key, _)| key != "NODE_EXTRA_CA_CERTS"));
    }

    #[test]
    fn only_a_proxy_address_node_cannot_read_turns_its_env_proxy_off() {
        for value in ["127.0.0.1:7890", "localhost:7890", "socks5h://127.0.0.1:7890", "http://", " https:// ", " "] {
            assert!(proxy_stops_node(value), "{value:?}");
        }
        for value in ["", "http://127.0.0.1:7890", "https://user:pass@proxy.example:8443", " HTTP://localhost:7890 "] {
            assert!(!proxy_stops_node(value), "{value:?}");
        }
    }
}
