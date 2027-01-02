use std::{
    fs, io,
    io::Write,
    path::{Path, PathBuf},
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

pub fn save<T: Serialize + DeserializeOwned>(path: &Path, value: &T) -> Result<()> {
    let bytes =
        serde_json::to_vec_pretty(value).map_err(|error| Error::failed(error.to_string()))?;
    if let Some(parent) = path.parent() {
        folders(parent).map_err(|error| io_error(parent, &error))?;
    }
    let (fresh, mut file) =
        crate::replace::temporary_beside(path, true).map_err(|error| io_error(path, &error))?;
    let written = file
        .write_all(&bytes)
        .and_then(|()| crate::replace::reach_disk(&file));
    drop(file);
    if let Err(error) = written {
        let _ = fs::remove_file(&fresh);
        return Err(io_error(&fresh, &error));
    }
    if let Ok(previous) = fs::read(path)
        && serde_json::from_slice::<T>(&previous).is_ok()
    {
        let _ = write_private(&backup(path), &previous);
    }
    crate::replace::retrying(|| fs::rename(&fresh, path)).map_err(|error| {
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

fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let (fresh, mut file) = crate::replace::temporary_beside(path, true)?;
    let written = file
        .write_all(bytes)
        .and_then(|()| crate::replace::reach_disk(&file));
    drop(file);
    let moved = written.and_then(|()| crate::replace::retrying(|| fs::rename(&fresh, path)));
    if moved.is_err() {
        let _ = fs::remove_file(&fresh);
    }
    moved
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

    #[test]
    fn a_valid_json_of_the_wrong_shape_never_replaces_a_good_backup() {
        let dir = TestDir::new("store-wrong-shape");
        let file = dir.join("state.json");
        save(&file, &vec![1u8]).unwrap();
        save(&file, &vec![2u8]).unwrap();
        fs::write(&file, br#"{"wrong":true}"#).unwrap();
        save(&file, &vec![3u8]).unwrap();
        let kept: Vec<u8> = serde_json::from_slice(&fs::read(backup(&file)).unwrap()).unwrap();
        assert_eq!(kept, [1]);
    }

    #[test]
    fn concurrent_saves_do_not_collide_on_temporary_files() {
        let dir = TestDir::new("store-concurrent");
        let file = dir.join("state.json");
        std::thread::scope(|scope| {
            for round in 0..2u8 {
                let target = file.clone();
                scope.spawn(move || {
                    for step in 0..4u8 {
                        save(&target, &vec![round, step]).unwrap();
                    }
                });
            }
        });
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Ready(value) if value.len() == 2));
        let temps = fs::read_dir(dir.path())
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().ends_with(".tmp"))
            .count();
        assert_eq!(temps, 0);
    }

    #[cfg(windows)]
    #[test]
    fn saving_retries_when_another_reader_holds_the_file_open() {
        use std::os::windows::fs::OpenOptionsExt;

        let dir = TestDir::new("store-sharing");
        let file = dir.join("state.json");
        save(&file, &vec![1u8]).unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(&file)
            .unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(80));
            drop(held);
        });
        save(&file, &vec![2u8]).unwrap();
        release.join().unwrap();
        assert!(matches!(load::<Vec<u8>>(&file), Loaded::Ready(value) if value == [2]));
        assert_eq!(
            serde_json::from_slice::<Vec<u8>>(&fs::read(backup(&file)).unwrap()).unwrap(),
            [1]
        );
    }
}
