use std::path::{Component, Path, PathBuf};

use crate::node::NodeSearch;

pub(crate) const NOT_THERE: &str = "not there";

pub(crate) const SHARED_PLACE: &str = "skipped: other users on this computer can change files in this folder, so Fuyu uses its own Node instead (set FUYU_NODE to pick one yourself)";

pub(crate) const RELATIVE_PLACE: &str = "skipped: a relative folder on PATH";

pub(crate) fn vet(search: &NodeSearch, candidate: &Path, windows: bool) -> Result<PathBuf, String> {
    let real = std::fs::canonicalize(candidate).map(plain).map_err(|_| NOT_THERE.to_string())?;
    if search.explicit.as_deref() == Some(candidate) {
        return Ok(candidate.to_path_buf());
    }
    if !candidate.is_absolute() {
        return Err(RELATIVE_PLACE.into());
    }
    if windows {
        let mut roots = search.trusted_roots.clone();
        roots.extend(search.trusted_roots.iter().filter_map(|root| std::fs::canonicalize(root).ok().map(plain)));
        return windows_choice(candidate, &real, &roots);
    }
    if open_to_others(candidate) || open_to_others(&real) {
        return Err(SHARED_PLACE.into());
    }
    Ok(candidate.to_path_buf())
}

pub(crate) fn windows_choice(candidate: &Path, real: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    match (within(candidate, roots), within(real, roots)) {
        (true, true) => Ok(candidate.to_path_buf()),
        (false, true) => Ok(real.to_path_buf()),
        _ => Err(SHARED_PLACE.into()),
    }
}

pub(crate) fn within(path: &Path, roots: &[PathBuf]) -> bool {
    let parts = folded(path);
    roots.iter().map(|root| folded(root)).any(|root| !root.is_empty() && parts.len() > root.len() && parts.starts_with(&root))
}

fn folded(path: &Path) -> Vec<String> {
    path.components()
        .filter(|part| !matches!(part, Component::CurDir))
        .map(|part| part.as_os_str().to_string_lossy().to_lowercase())
        .collect()
}

fn plain(path: PathBuf) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if rest.as_bytes().get(1) == Some(&b':') => PathBuf::from(rest),
        _ => path,
    }
}

#[cfg(unix)]
pub(crate) fn open_to_others(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    const OTHERS_WRITE: u32 = 0o002;
    const STICKY: u32 = 0o1000;
    let file_open = std::fs::metadata(path).is_ok_and(|meta| meta.permissions().mode() & OTHERS_WRITE != 0);
    file_open
        || path.ancestors().skip(1).filter(|dir| !dir.as_os_str().is_empty()).enumerate().any(|(depth, dir)| {
            std::fs::metadata(dir).is_ok_and(|meta| {
                let mode = meta.permissions().mode();
                mode & OTHERS_WRITE != 0 && (depth == 0 || mode & STICKY == 0)
            })
        })
}

#[cfg(not(unix))]
pub(crate) fn open_to_others(_path: &Path) -> bool {
    false
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::{windows_choice, within, SHARED_PLACE};

    fn roots() -> Vec<PathBuf> {
        ["C:/Users/me", "C:/Users/me/AppData/Local", "C:/Program Files", "C:/Program Files (x86)"].iter().map(PathBuf::from).collect()
    }

    #[test]
    fn a_node_in_a_folder_every_user_can_write_is_not_run() {
        let nvm = Path::new("C:/nvm4w/nodejs/node.exe");
        assert_eq!(windows_choice(nvm, nvm, &roots()).unwrap_err(), SHARED_PLACE);
        let other_drive = Path::new("D:/nodejs/node.exe");
        assert!(windows_choice(other_drive, other_drive, &roots()).is_err());
        let look_alike = Path::new("C:/Program Files Evil/node.exe");
        assert!(windows_choice(look_alike, look_alike, &roots()).is_err());
        let root_itself = Path::new("C:/Program Files");
        assert!(!within(root_itself, &roots()));
    }

    #[test]
    fn a_link_out_of_a_shared_folder_runs_its_own_target_and_protected_places_run_as_found() {
        let link = Path::new("C:/nvm4w/nodejs/node.exe");
        let target = Path::new("C:/Users/me/AppData/Roaming/nvm/v26.13.1/node.exe");
        assert_eq!(windows_choice(link, target, &roots()).unwrap(), target);
        let installed = Path::new("c:/program files/nodejs/node.exe");
        assert_eq!(windows_choice(installed, installed, &roots()).unwrap(), installed);
        let escaping = Path::new("C:/Users/me/AppData/Local/Volta/bin/node.exe");
        assert!(windows_choice(escaping, Path::new("C:/nvm4w/evil/node.exe"), &roots()).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn on_unix_a_node_in_a_world_writable_folder_is_skipped() {
        use std::{fs, os::unix::fs::PermissionsExt};

        use crate::node::NodeSearch;
        let dir = std::env::temp_dir().join(format!("fuyu-node-trust-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("bin")).unwrap();
        let node = dir.join("bin").join("node");
        fs::write(&node, b"").unwrap();
        let search = NodeSearch::default();
        fs::set_permissions(dir.join("bin"), fs::Permissions::from_mode(0o755)).unwrap();
        assert_eq!(super::vet(&search, &node, false).unwrap(), node);
        fs::set_permissions(dir.join("bin"), fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(super::vet(&search, &node, false).unwrap_err(), SHARED_PLACE);
        fs::set_permissions(dir.join("bin"), fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(super::vet(&search, &node, false).is_err(), "anyone can drop a node into a sticky folder");
        fs::set_permissions(dir.join("bin"), fs::Permissions::from_mode(0o755)).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o1777)).unwrap();
        assert!(super::vet(&search, &node, false).is_ok(), "a sticky folder higher up cannot swap bin");
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(super::vet(&search, Path::new("bin/node"), false).is_err());
        let explicit = NodeSearch { explicit: Some(node.clone()), ..NodeSearch::default() };
        fs::set_permissions(dir.join("bin"), fs::Permissions::from_mode(0o777)).unwrap();
        assert_eq!(super::vet(&explicit, &node, false).unwrap(), node);
        let _ = fs::remove_dir_all(&dir);
    }
}
