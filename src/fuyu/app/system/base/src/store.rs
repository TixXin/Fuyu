use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
    thread,
    time::Duration,
};

use serde::{Serialize, de::DeserializeOwned};

use crate::{Error, Result, clock};

#[derive(Debug)]
pub enum Loaded<T> {
    Missing,
    Ready(T),
    Restored(T),
    Damaged,
    Unreadable(Error),
}

pub fn load<T: DeserializeOwned>(path: &Path) -> Loaded<T> {
    match read::<T>(path) {
        Ok(Some(value)) => Loaded::Ready(value),
        Ok(None) => match read::<T>(&backup(path)) {
            Ok(Some(value)) => Loaded::Restored(value),
            Ok(None) | Err(Fault::Damaged) => Loaded::Missing,
            Err(Fault::Io(error)) => Loaded::Unreadable(error),
        },
        Err(Fault::Io(error)) => Loaded::Unreadable(error),
        Err(Fault::Damaged) => {
            let aside = with_suffix(path, &format!("bad-{}", clock::wall_ms()));
            if let Err(error) = fs::rename(path, &aside) {
                return Loaded::Unreadable(io_error(path, &error));
            }
            match read::<T>(&backup(path)) {
                Ok(Some(value)) => Loaded::Restored(value),
                _ => Loaded::Damaged,
            }
        }
    }
}

pub fn save<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    let bytes =
        serde_json::to_vec_pretty(value).map_err(|error| Error::failed(error.to_string()))?;
    if let Some(parent) = path.parent() {
        folders(parent).map_err(|error| io_error(parent, &error))?;
    }
    let fresh = with_suffix(path, "tmp");
    write_through(&fresh, &bytes).map_err(|error| io_error(&fresh, &error))?;
    if let Ok(previous) = fs::read(path)
        && serde_json::from_slice::<serde_json::Value>(&previous).is_ok()
    {
        let _ = write_through(&backup(path), &previous);
    }
    replace(&fresh, path).map_err(|error| {
        let _ = fs::remove_file(&fresh);
        io_error(path, &error)
    })
}

enum Fault {
    Io(Error),
    Damaged,
}

fn read<T: DeserializeOwned>(path: &Path) -> std::result::Result<Option<T>, Fault> {
    match fs::read(path) {
        Ok(bytes) => serde_json::from_slice(&bytes)
            .map(Some)
            .map_err(|_| Fault::Damaged),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Fault::Io(io_error(path, &error))),
    }
}

fn folders(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(path)
}

fn write_through(path: &Path, bytes: &[u8]) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let mut file = options.open(path)?;
    file.write_all(bytes)?;
    crate::replace::reach_disk(&file)
}

fn replace(from: &Path, to: &Path) -> io::Result<()> {
    let mut tries = 0;
    loop {
        match fs::rename(from, to) {
            Err(error) if error.kind() == io::ErrorKind::PermissionDenied && tries < 10 => {
                tries += 1;
                thread::sleep(Duration::from_millis(20));
            }
            done => return done,
        }
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".");
    name.push(suffix);
    PathBuf::from(name)
}

fn backup(path: &Path) -> PathBuf {
    with_suffix(path, "bak")
}

fn io_error(path: &Path, error: &io::Error) -> Error {
    Error::failed(format!("{}: {error}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;

    #[test]
    fn a_damaged_file_is_set_aside_and_the_last_good_copy_comes_back() {
        let dir = TestDir::new("store-damaged");
        let file = dir.join("state.json");
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Missing));
        save(&file, &vec![1u8]).unwrap();
        save(&file, &vec![1u8, 2]).unwrap();
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Ready(value) if value == [1, 2]));
        fs::write(&file, b"{half").unwrap();
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Restored(value) if value == [1]));
        assert!(!file.exists());
        let aside = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("state.json.bad-")
            });
        assert!(aside);
    }

    #[test]
    fn a_damaged_file_without_a_copy_says_so_and_never_becomes_the_backup() {
        let dir = TestDir::new("store-lost");
        let file = dir.join("state.json");
        fs::write(&file, b"not json").unwrap();
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Damaged));
        fs::write(&file, b"not json").unwrap();
        save(&file, &vec![3u8]).unwrap();
        assert!(!backup(&file).exists());
    }

    #[cfg(unix)]
    #[test]
    fn what_is_saved_is_for_this_account_alone() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        let dir = TestDir::new("store-private");
        let file = dir.join("made/state.json");
        save(&file, &vec![1u8]).unwrap();
        save(&file, &vec![2u8]).unwrap();
        assert_eq!(mode(&file), 0o600);
        assert_eq!(mode(&backup(&file)), 0o600);
        assert_eq!(mode(&dir.join("made")), 0o700);
        let theirs = dir.join("theirs");
        fs::write(&theirs, "mine").unwrap();
        symlink(&theirs, with_suffix(&file, "tmp")).unwrap();
        save(&file, &vec![3u8]).unwrap();
        assert_eq!(fs::read_to_string(&theirs).unwrap(), "mine");
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Ready(value) if value == [3]));
    }

    #[test]
    fn a_file_that_cannot_be_read_is_left_alone() {
        let dir = TestDir::new("store-unreadable");
        let file = dir.join("state.json");
        fs::create_dir_all(&file).unwrap();
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Unreadable(_)));
        assert!(save(&file, &vec![1u8]).is_err());
        assert!(file.is_dir());
    }
}
