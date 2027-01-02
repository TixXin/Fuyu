use std::{
    fs,
    io::{self, Read, Write},
    path::{Path, PathBuf},
    thread,
    time::{Duration, SystemTime, UNIX_EPOCH},
};

use crate::{Error, Result, files, reply::Call};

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
    publish(path, private, true, &Call::default(), fill)
}

pub fn copy(reader: &mut impl Read, file: &mut fs::File, call: &Call) -> io::Result<()> {
    let mut buffer = vec![0; 64 * 1024];
    loop {
        call.check_io()?;
        let n = match reader.read(&mut buffer) {
            Ok(0) => return Ok(()),
            Ok(n) => n,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(error) => return Err(error),
        };
        call.check_io()?;
        file.write_all(&buffer[..n])?;
    }
}

pub fn publish(
    path: &Path,
    private: bool,
    replace: bool,
    call: &Call,
    fill: impl FnOnce(&mut fs::File) -> io::Result<()>,
) -> io::Result<()> {
    call.check_io()?;
    let (temporary, mut file) = temporary_beside(path, private)?;
    let done = call
        .check_io()
        .and_then(|()| fill(&mut file))
        .and_then(|()| call.check_io())
        .and_then(|()| {
            if replace {
                keep_mode(path, &file)
            } else {
                Ok(())
            }
        })
        .and_then(|()| reach_disk(&file));
    drop(file);
    let done = done.and_then(|()| move_to(&temporary, path, replace, call));
    if done.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    done
}

pub fn move_to(from: &Path, to: &Path, replace: bool, call: &Call) -> io::Result<()> {
    retrying(|| {
        call.check_io()?;
        if replace {
            fs::rename(from, to)
        } else {
            files::rename_new(from, to)
        }
    })
}

pub(crate) fn temporary_beside(path: &Path, private: bool) -> io::Result<(PathBuf, fs::File)> {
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

    #[cfg(any(windows, target_os = "macos"))]
    #[test]
    fn a_file_created_during_copy_wins_without_replacement() {
        let dir = TestDir::new("publish-new");
        let path = dir.join("arrived");
        let result = publish(&path, false, false, &Call::default(), |file| {
            file.write_all(b"copy")?;
            fs::write(&path, b"new")
        });
        assert_eq!(result.unwrap_err().kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(path).unwrap(), b"new");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 1);
    }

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

    #[cfg(windows)]
    #[test]
    fn sharing_violations_are_retried_before_giving_up() {
        let mut attempts = 0;
        let recovered = retrying(|| {
            attempts += 1;
            if attempts < 3 {
                Err(io::Error::from_raw_os_error(32))
            } else {
                Ok("saved")
            }
        })
        .unwrap();
        assert_eq!((recovered, attempts), ("saved", 3));

        let mut exhausted = 0;
        let err = retrying::<()>(|| {
            exhausted += 1;
            Err(io::Error::from_raw_os_error(32))
        })
        .unwrap_err();
        assert_eq!((err.raw_os_error(), exhausted), (Some(32), WAITS.len() + 1));
    }
}
