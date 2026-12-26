use std::{
    fs, io,
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{Error, Result};

const WAITS: [Duration; 3] = [
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(150),
];

pub fn refuse_link(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(found) if found.file_type().is_symlink() => Err(Error::invalid(format!(
            "{} is a link and is not written through",
            path.display()
        ))),
        _ => Ok(()),
    }
}

pub fn retrying<T>(mut step: impl FnMut() -> io::Result<T>) -> io::Result<T> {
    const SHARING_VIOLATION: i32 = 32;
    let mut waits = WAITS.iter();
    loop {
        match step() {
            Err(error)
                if error.kind() == io::ErrorKind::PermissionDenied
                    || cfg!(windows) && error.raw_os_error() == Some(SHARING_VIOLATION) =>
            {
                match waits.next() {
                    Some(wait) => thread::sleep(*wait),
                    None => return Err(error),
                }
            }
            done => return done,
        }
    }
}

#[cfg(target_os = "macos")]
pub fn reach_disk(file: &fs::File) -> io::Result<()> {
    file.sync_all()
        .or_else(|refused| crate::files::flush_without_full(file, refused))
}

#[cfg(not(target_os = "macos"))]
pub fn reach_disk(file: &fs::File) -> io::Result<()> {
    file.sync_all()
}

pub fn whole(
    path: &Path,
    private: bool,
    fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    let (temporary, mut file) = temporary_beside(path, private)?;
    let done = fill(&mut file)
        .and_then(|()| keep_mode(path, &file))
        .and_then(|()| reach_disk(&file));
    drop(file);
    let done = done.and_then(|()| retrying(|| fs::rename(&temporary, path)));
    if done.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    done
}

fn temporary_beside(path: &Path, private: bool) -> io::Result<(PathBuf, fs::File)> {
    let parent = path.parent().ok_or(io::ErrorKind::InvalidInput)?;
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if private {
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    }
    #[cfg(not(unix))]
    let _ = private;
    let mut attempt = 0u32;
    loop {
        let name = format!(".fuyu-{}-{now}-{attempt}.tmp", std::process::id());
        let temporary = parent.join(name);
        match options.open(&temporary) {
            Ok(file) => return Ok((temporary, file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists && attempt < 100 => {
                attempt += 1;
            }
            Err(error) => return Err(error),
        }
    }
}

fn keep_mode(path: &Path, file: &fs::File) -> io::Result<()> {
    if cfg!(unix)
        && let Ok(previous) = fs::metadata(path)
    {
        file.set_permissions(previous.permissions())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_dir::TestDir;
    use std::io::Write;

    #[test]
    fn a_file_is_replaced_whole_or_left_as_it_was() {
        let dir = TestDir::new("replace-whole");
        let path = dir.join("kept");
        whole(&path, true, |file| file.write_all(b"one")).unwrap();
        whole(&path, true, |file| file.write_all(b"two")).unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        let half = whole(&path, true, |file| {
            file.write_all(b"ha")?;
            Err(io::ErrorKind::Other.into())
        });
        assert!(half.is_err());
        assert_eq!(fs::read(&path).unwrap(), b"two");
        fs::create_dir(dir.join("folder")).unwrap();
        fs::write(dir.join("folder/inside"), b"x").unwrap();
        assert!(whole(&dir.join("folder"), true, |file| file.write_all(b"x")).is_err());
        assert_eq!(
            fs::read_dir(dir.path()).unwrap().count(),
            2,
            "no temporary stays"
        );
        assert!(refuse_link(&path).is_ok() && refuse_link(&dir.join("missing")).is_ok());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_disk_that_refuses_the_full_flush_is_still_written_through() {
        let refusing = fs::File::open("/dev").unwrap();
        assert!(refusing.sync_all().is_err(), "the full flush is refused here");
        reach_disk(&refusing).unwrap();
        let other = fs::File::open("/dev/null").unwrap();
        assert_eq!(reach_disk(&other).unwrap_err().raw_os_error(), Some(19));
    }
}
