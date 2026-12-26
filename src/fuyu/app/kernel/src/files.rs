use std::{
    fs::{self, File},
    io::{Error, ErrorKind, Result, Write},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

const TRIES: u32 = 5;
const PAUSE: Duration = Duration::from_millis(40);

static NEXT: AtomicU64 = AtomicU64::new(0);

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_millis() as u64)
}

pub fn unused_name() -> String {
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    format!("{}-{}-{number}", now_ms(), std::process::id())
}

fn is_held(error: &Error) -> bool {
    let held_by_another = cfg!(windows) && matches!(error.raw_os_error(), Some(32 | 33));
    held_by_another || error.kind() == ErrorKind::PermissionDenied
}

fn patiently<T>(mut work: impl FnMut() -> Result<T>) -> Result<T> {
    let mut left = TRIES;
    loop {
        match work() {
            Err(error) if left > 1 && is_held(&error) => {
                left -= 1;
                std::thread::sleep(PAUSE);
            }
            other => return other,
        }
    }
}

pub fn private() -> fs::OpenOptions {
    let mut options = fs::OpenOptions::new();
    options.create(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn takes_no_full_flush(refused: &Error) -> bool {
    matches!(refused.raw_os_error(), Some(22 | 25 | 45 | 78 | 102))
}

pub fn reach_disk(file: &File) -> Result<()> {
    match file.sync_all() {
        Err(refused) if cfg!(target_os = "macos") && takes_no_full_flush(&refused) => Ok(()),
        done => done,
    }
}

pub fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let folder = path
        .parent()
        .ok_or_else(|| Error::from(ErrorKind::InvalidInput))?;
    fs::create_dir_all(folder)?;
    let name = path
        .file_name()
        .map(|name| name.to_string_lossy().into_owned());
    let staged = folder.join(format!(".{}.{}", name.unwrap_or_default(), unused_name()));
    let written = private()
        .write(true)
        .truncate(true)
        .open(&staged)
        .and_then(|mut file| file.write_all(bytes).and_then(|()| reach_disk(&file)))
        .and_then(|()| patiently(|| fs::rename(&staged, path)));
    if written.is_err() {
        let _ = fs::remove_file(&staged);
    }
    written
}

pub fn read(path: &Path) -> Result<Option<Vec<u8>>> {
    match patiently(|| fs::read(path)) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn rename(from: &Path, to: &Path) -> Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    patiently(|| fs::rename(from, to))
}

pub fn copy_tree(from: &Path, to: &Path, skip: &dyn Fn(&Path) -> bool) -> Result<()> {
    fs::create_dir_all(to)?;
    let mut left = vec![PathBuf::new()];
    while let Some(folder) = left.pop() {
        for entry in fs::read_dir(from.join(&folder))? {
            let entry = entry?;
            let inner = folder.join(entry.file_name());
            if skip(&inner) {
                continue;
            }
            let kind = entry.file_type()?;
            if kind.is_dir() {
                fs::create_dir_all(to.join(&inner))?;
                left.push(inner);
            } else if kind.is_file() {
                patiently(|| fs::copy(entry.path(), to.join(&inner)))?;
            }
        }
    }
    Ok(())
}

pub fn discard(path: &Path, trash: &Path) -> Result<()> {
    if path.symlink_metadata().is_err() {
        return Ok(());
    }
    let aside = trash.join(unused_name());
    rename(path, &aside)?;
    let _ = fs::remove_dir_all(&aside).or_else(|_| fs::remove_file(&aside));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_disk_without_a_full_flush_may_skip_it() {
        let forgiven = |code| takes_no_full_flush(&Error::from_raw_os_error(code));
        assert!([22, 25, 45, 78, 102].into_iter().all(forgiven));
        assert!(![5, 28, 30].into_iter().any(forgiven));
    }

    #[test]
    fn a_file_is_replaced_whole_and_nothing_is_left_beside_it() {
        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("a").join("b.json");
        assert!(read(&path).unwrap().is_none());
        write(&path, b"one").unwrap();
        write(&path, b"two").unwrap();
        assert_eq!(read(&path).unwrap().unwrap(), b"two");
        let folder = path.parent().unwrap();
        assert_eq!(fs::read_dir(folder).unwrap().count(), 1);
        assert!(read(folder).is_err());
        assert!(write(folder, b"x").is_err());
        assert_eq!(fs::read_dir(home.path()).unwrap().count(), 1);
    }

    #[test]
    fn a_folder_is_copied_without_what_is_skipped_and_then_thrown_away() {
        let home = tempfile::tempdir().unwrap();
        let (from, to) = (home.path().join("from"), home.path().join("to"));
        write(&from.join("x/y.txt"), b"y").unwrap();
        write(&from.join("cache/big"), b"big").unwrap();
        copy_tree(&from, &to, &|path| path.starts_with("cache")).unwrap();
        assert_eq!(fs::read(to.join("x/y.txt")).unwrap(), b"y");
        assert!(!to.join("cache").exists());
        let trash = home.path().join("trash");
        discard(&from, &trash).unwrap();
        discard(&from, &trash).unwrap();
        assert!(!from.exists());
        assert_eq!(fs::read_dir(trash).unwrap().count(), 0);
    }

    #[cfg(windows)]
    #[test]
    fn a_file_held_briefly_by_another_handle_is_still_read_and_replaced() {
        use std::os::windows::fs::OpenOptionsExt;

        let home = tempfile::tempdir().unwrap();
        let path = home.path().join("roster.json");
        write(&path, b"one").unwrap();
        let hold = |path: &Path| {
            let held = fs::OpenOptions::new()
                .read(true)
                .share_mode(0)
                .open(path)
                .unwrap();
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(60));
                drop(held);
            })
        };
        let release = hold(&path);
        assert_eq!(read(&path).unwrap().unwrap(), b"one");
        release.join().unwrap();

        let release = hold(&path);
        write(&path, b"two").unwrap();
        release.join().unwrap();
        assert_eq!(read(&path).unwrap().unwrap(), b"two");
    }
}
