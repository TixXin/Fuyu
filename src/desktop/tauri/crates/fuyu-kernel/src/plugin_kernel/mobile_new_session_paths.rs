use std::{
    fs,
    path::{Component, Path, PathBuf},
};

use super::AllowedNewSessionDir;

const FORBIDDEN_HOME_SUBDIRS: &[&str] = &[
    ".claude",
    ".codex",
    ".gemini",
    ".cursor",
    ".workbuddy",
    ".dsh",
    ".fuyu",
    ".kimi-code",
    ".copilot",
    ".factory",
    ".pi",
    ".qoder",
    ".qwen",
    ".trae",
    ".ssh",
    ".gnupg",
    ".aws",
    ".config",
    ".kube",
    ".docker",
    ".local",
    ".cargo",
    ".rustup",
    ".npm",
    ".nvm",
    ".pnpm-store",
    ".yarn",
    ".bun",
    ".deno",
    ".volta",
    ".pyenv",
    ".rbenv",
    ".sdkman",
    ".gem",
    "Library",
    "AppData",
];

const UNIX_FORBIDDEN_PREFIXES: &[&str] = &[
    "/System",
    "/Library",
    "/Applications",
    "/usr",
    "/bin",
    "/sbin",
    "/etc",
    "/private/etc",
    "/dev",
    "/proc",
    "/sys",
    "/boot",
    "/root",
    "/cores",
    "/net",
    "/Network",
    "/var/db",
    "/var/log",
    "/var/root",
    "/var/run",
    "/var/spool",
    "/var/vm",
    "/private/var/db",
    "/private/var/log",
    "/private/var/root",
    "/private/var/run",
    "/private/var/spool",
    "/private/var/vm",
    "/tmp",
    "/private/tmp",
    "/var/tmp",
    "/private/var/tmp",
];

const UNIX_FORBIDDEN_EXACT: &[&str] = &[
    "/",
    "/var",
    "/private",
    "/private/var",
    "/Volumes",
    "/Users",
    "/home",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DirValidationError {
    Empty,
    NetworkPath,
    NotFound,
    NotDirectory,
    ForbiddenLocation,
    NotTrustedByClaude,
}

impl DirValidationError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Empty => "Folder path cannot be empty.",
            Self::NetworkPath => "Network paths cannot be added for mobile new sessions.",
            Self::NotFound => "The selected folder does not exist.",
            Self::NotDirectory => "The selected path is not a folder.",
            Self::ForbiddenLocation => "Home, root, system, Fuyu data and agent config folders cannot be allowed.",
            Self::NotTrustedByClaude => "Open this folder once in Claude Code on the computer and accept the workspace trust prompt before allowing it.",
        }
    }
}

pub fn validate_allowed_dir_path(raw: &str, home_dir: &Path, app_dir: &Path) -> Result<PathBuf, DirValidationError> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.contains('\0') {
        return Err(DirValidationError::Empty);
    }
    if is_network_path_raw(trimmed) {
        return Err(DirValidationError::NetworkPath);
    }
    let canonical = fs::canonicalize(trimmed).map_err(|_| DirValidationError::NotFound)?;
    if !canonical.is_dir() {
        return Err(DirValidationError::NotDirectory);
    }
    let cleaned = strip_verbatim_prefix(&canonical).ok_or(DirValidationError::NetworkPath)?;
    if is_network_path_raw(&cleaned.to_string_lossy()) || on_network_volume(&cleaned) {
        return Err(DirValidationError::NetworkPath);
    }
    if is_forbidden_dir(&cleaned, home_dir, app_dir) {
        return Err(DirValidationError::ForbiddenLocation);
    }
    Ok(cleaned)
}

pub fn verify_allowed_dir_for_launch(
    stored: &AllowedNewSessionDir,
    home_dir: &Path,
    app_dir: &Path,
) -> Result<PathBuf, &'static str> {
    let raw = Path::new(&stored.path);
    let canonical = fs::canonicalize(raw).map_err(|_| "DIR_GONE")?;
    if !canonical.is_dir() {
        return Err("DIR_GONE");
    }
    let Some(cleaned) = strip_verbatim_prefix(&canonical) else {
        return Err("DIR_CHANGED");
    };
    if path_compare_key(&cleaned) != path_compare_key(raw) {
        return Err("DIR_CHANGED");
    }
    if is_network_path_raw(&cleaned.to_string_lossy())
        || on_network_volume(&cleaned)
        || is_forbidden_dir(&cleaned, home_dir, app_dir)
    {
        return Err("DIR_CHANGED");
    }
    if !claude_dir_trusted(home_dir, &cleaned) {
        return Err("DIR_NOT_TRUSTED");
    }
    Ok(cleaned)
}

pub fn claude_dir_trusted(home_dir: &Path, canonical_dir: &Path) -> bool {
    let config_path = home_dir.join(".claude.json");
    let Ok(raw) = fs::read_to_string(&config_path) else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return false;
    };
    let Some(projects) = value.get("projects").and_then(|v| v.as_object()) else {
        return false;
    };
    let target_key = path_compare_key(canonical_dir);
    for (raw_key, entry) in projects {
        if entry.get("hasTrustDialogAccepted").and_then(|v| v.as_bool()) != Some(true) {
            continue;
        }
        let key_path = Path::new(raw_key);
        if path_compare_key(key_path) == target_key {
            return true;
        }
        if let Ok(resolved) = fs::canonicalize(key_path) {
            if let Some(stripped) = strip_verbatim_prefix(&resolved) {
                if path_compare_key(&stripped) == target_key {
                    return true;
                }
            }
        }
    }
    false
}

pub fn display_path_for_phone(path: &Path, home_dir: &Path) -> String {
    let cleaned = strip_verbatim_prefix(path).unwrap_or_else(|| path.to_path_buf());
    let home = fs::canonicalize(home_dir)
        .ok()
        .and_then(|p| strip_verbatim_prefix(&p))
        .unwrap_or_else(|| home_dir.to_path_buf());
    let cleaned_key = path_compare_key(&cleaned);
    let home_key = path_compare_key(&home);
    if cleaned_key == home_key {
        return "~".to_owned();
    }
    let home_prefix = if home_key.ends_with('/') {
        home_key.clone()
    } else {
        format!("{home_key}/")
    };
    if cleaned_key.starts_with(&home_prefix) {
        let raw_str = cleaned.to_string_lossy().replace('\\', "/");
        let home_str = home.to_string_lossy().replace('\\', "/");
        let trimmed_home = home_str.trim_end_matches('/');
        if raw_str.len() > trimmed_home.len() {
            let suffix = &raw_str[trimmed_home.len()..];
            if suffix.starts_with('/') {
                return format!("~{suffix}");
            }
        }
    }
    cleaned.to_string_lossy().to_string()
}

pub(crate) fn path_compare_key(path: &Path) -> String {
    let stripped = strip_verbatim_prefix(path).unwrap_or_else(|| path.to_path_buf());
    let mut normalized = stripped.to_string_lossy().replace('\\', "/");
    while normalized.len() > 1
        && normalized.ends_with('/')
        && !(normalized.len() == 3 && normalized.as_bytes().get(1) == Some(&b':'))
    {
        normalized.pop();
    }
    if cfg!(any(windows, target_os = "macos")) {
        normalized.to_ascii_lowercase()
    } else {
        normalized
    }
}

pub fn is_other_user_home_key(cand_key: &str, home_key: &str) -> bool {
    let Some((parent, _)) = home_key.rsplit_once('/') else {
        return false;
    };
    let is_users_root = parent.eq_ignore_ascii_case("/users")
        || parent.eq_ignore_ascii_case("/home")
        || (parent.len() == 8
            && parent.as_bytes().get(1) == Some(&b':')
            && parent[2..].eq_ignore_ascii_case("/users"));
    if !is_users_root {
        return false;
    }
    is_same_or_inside(cand_key, parent) && !is_same_or_inside(cand_key, home_key)
}

pub(crate) fn strip_verbatim_prefix(path: &Path) -> Option<PathBuf> {
    let text = path.to_string_lossy();
    if text.to_ascii_lowercase().starts_with(r"\\?\unc\") {
        return None;
    }
    if let Some(rest) = text.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return Some(PathBuf::from(rest));
        }
    }
    Some(path.to_path_buf())
}

fn rule_key(raw: &str) -> String {
    if cfg!(any(windows, target_os = "macos")) {
        raw.to_ascii_lowercase()
    } else {
        raw.to_owned()
    }
}

fn is_network_path_raw(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    if lower.starts_with(r"\\?\unc\") {
        return true;
    }
    if let Some(rest) = raw.strip_prefix(r"\\?\") {
        if rest.as_bytes().get(1) == Some(&b':') {
            return false;
        }
        return true;
    }
    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return true;
    }
    if cfg!(target_os = "macos") {
        lower == "/net"
            || lower.starts_with("/net/")
            || lower == "/network"
            || lower.starts_with("/network/")
    } else {
        raw == "/net"
            || raw.starts_with("/net/")
            || raw == "/Network"
            || raw.starts_with("/Network/")
    }
}

#[cfg(target_os = "macos")]
fn on_network_volume(path: &Path) -> bool {
    fuyu_platform::macos::volume::is_local(path) != Some(true)
}

#[cfg(not(target_os = "macos"))]
fn on_network_volume(_path: &Path) -> bool {
    false
}

fn is_same_or_inside(candidate: &str, base: &str) -> bool {
    if candidate == base {
        return true;
    }
    let prefix = if base.ends_with('/') {
        base.to_owned()
    } else {
        format!("{base}/")
    };
    candidate.starts_with(&prefix)
}

fn is_root_path(path: &Path) -> bool {
    if path.parent().is_none() {
        return true;
    }
    let mut non_root = 0usize;
    for comp in path.components() {
        match comp {
            Component::Prefix(_) | Component::RootDir => {}
            _ => non_root += 1,
        }
    }
    non_root == 0
}

fn is_forbidden_dir(candidate: &Path, home_dir: &Path, app_dir: &Path) -> bool {
    if is_root_path(candidate) {
        return true;
    }
    let cand_key = path_compare_key(candidate);

    let home_resolved = fs::canonicalize(home_dir)
        .ok()
        .and_then(|p| strip_verbatim_prefix(&p))
        .unwrap_or_else(|| home_dir.to_path_buf());
    let home_key = path_compare_key(&home_resolved);
    if is_same_or_inside(&home_key, &cand_key) {
        return true;
    }
    if is_other_user_home_key(&cand_key, &home_key) {
        return true;
    }

    let app_resolved = fs::canonicalize(app_dir)
        .ok()
        .and_then(|p| strip_verbatim_prefix(&p))
        .unwrap_or_else(|| app_dir.to_path_buf());
    let app_key = path_compare_key(&app_resolved);
    if is_same_or_inside(&cand_key, &app_key) {
        return true;
    }

    for sub in FORBIDDEN_HOME_SUBDIRS {
        let sub_key = path_compare_key(&home_resolved.join(sub));
        if is_same_or_inside(&cand_key, &sub_key) {
            return true;
        }
    }

    if cfg!(windows) {
        return is_windows_system_dir(&cand_key, &home_key);
    }
    if UNIX_FORBIDDEN_EXACT.iter().any(|exact| cand_key == rule_key(exact)) {
        return true;
    }
    UNIX_FORBIDDEN_PREFIXES
        .iter()
        .any(|prefix| is_same_or_inside(&cand_key, &rule_key(prefix)))
}

fn is_windows_system_dir(cand_key: &str, home_key: &str) -> bool {
    let Some(rest) = cand_key.get(2..) else {
        return false;
    };
    if !cand_key.as_bytes().get(1).is_some_and(|b| *b == b':') {
        return false;
    }
    let prefixes = [
        "/windows",
        "/program files",
        "/program files (x86)",
        "/programdata",
        "/$recycle.bin",
        "/system volume information",
    ];
    if prefixes.iter().any(|prefix| is_same_or_inside(rest, prefix)) {
        return true;
    }
    if let Ok(sys_root) = std::env::var("SystemRoot") {
        let sys_key = path_compare_key(Path::new(&sys_root));
        if !sys_key.is_empty() && is_same_or_inside(cand_key, &sys_key) {
            return true;
        }
    }
    for var in ["APPDATA", "LOCALAPPDATA"] {
        if let Ok(val) = std::env::var(var) {
            let key = path_compare_key(Path::new(&val));
            if !key.is_empty() && is_same_or_inside(&key, home_key) && is_same_or_inside(cand_key, &key) {
                return true;
            }
        }
    }
    false
}
