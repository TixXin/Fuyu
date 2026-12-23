use std::{fs, io, io::Write, path::Path};

#[cfg(unix)]
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

#[cfg(unix)]
const OWNER_ONLY_FILE: u32 = 0o600;
#[cfg(unix)]
const OTHERS_BITS: u32 = 0o077;

pub fn write(path: &Path, content: &[u8]) -> io::Result<()> {
    written(path, content).map(|_| ())
}

pub(crate) fn written(path: &Path, content: &[u8]) -> io::Result<fs::File> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    options.mode(OWNER_ONLY_FILE);
    let mut file = options.open(path)?;
    file.write_all(content)?;
    Ok(file)
}

#[cfg(unix)]
pub fn tighten(path: &Path) -> io::Result<bool> {
    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(false);
    }
    let mode = meta.permissions().mode() & 0o7777;
    if mode & OTHERS_BITS == 0 {
        return Ok(false);
    }
    fs::set_permissions(path, fs::Permissions::from_mode(mode & !OTHERS_BITS))?;
    Ok(true)
}

#[cfg(not(unix))]
pub fn tighten(_path: &Path) -> io::Result<bool> {
    Ok(false)
}

pub fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink())
}

#[cfg(test)]
#[cfg(unix)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("fuyu-private-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn mode(path: &Path) -> u32 {
        fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
    }

    #[test]
    fn a_new_file_is_owner_only() {
        let dir = temp_dir("new");
        let path = dir.join("token.json");
        write(&path, b"secret").unwrap();
        assert_eq!(mode(&path), 0o600);
        assert_eq!(fs::read(&path).unwrap(), b"secret");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn an_existing_readable_file_becomes_owner_only_when_written() {
        let dir = temp_dir("existing");
        let path = dir.join("token.json");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        write(&path, b"new").unwrap();
        assert_eq!(mode(&path), 0o600);
        assert_eq!(fs::read(&path).unwrap(), b"new");
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_stale_file_or_symlink_in_the_way_is_replaced_not_reused() {
        let dir = temp_dir("stale");
        let stale = dir.join("token.json.tmp");
        fs::write(&stale, b"old").unwrap();
        fs::set_permissions(&stale, fs::Permissions::from_mode(0o644)).unwrap();
        let held = fs::File::open(&stale).unwrap();
        write(&stale, b"secret").unwrap();
        let mut seen = String::new();
        std::io::Read::read_to_string(&mut &held, &mut seen).unwrap();
        assert_eq!(seen, "old");
        assert_eq!(mode(&stale), 0o600);
        let target = dir.join("elsewhere");
        fs::write(&target, b"keep").unwrap();
        let link = dir.join("link.tmp");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        write(&link, b"secret").unwrap();
        assert_eq!(fs::read(&target).unwrap(), b"keep");
        assert!(!is_symlink(&link));
        assert_eq!(mode(&link), 0o600);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tighten_drops_group_and_other_bits_and_keeps_the_owners() {
        let dir = temp_dir("tighten");
        let script = dir.join("hook.sh");
        fs::write(&script, b"#!/bin/sh").unwrap();
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).unwrap();
        let folder = dir.join("notes");
        fs::create_dir(&folder).unwrap();
        fs::set_permissions(&folder, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(tighten(&script).unwrap());
        assert!(tighten(&folder).unwrap());
        assert_eq!(mode(&script), 0o700);
        assert_eq!(mode(&folder), 0o700);
        assert!(!tighten(&script).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn tighten_leaves_a_symlink_and_its_target_alone() {
        let dir = temp_dir("symlink");
        let target = dir.join("users-folder");
        fs::create_dir(&target).unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o755)).unwrap();
        let link = dir.join("link");
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert!(is_symlink(&link));
        assert!(!tighten(&link).unwrap());
        assert_eq!(mode(&target), 0o755);
        fs::remove_dir_all(&dir).unwrap();
    }
}
