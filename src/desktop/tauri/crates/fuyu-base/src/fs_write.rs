use std::{fs, io, path::Path, thread, time::Duration};

const RETRY_WAITS: [Duration; 3] = [Duration::from_millis(50), Duration::from_millis(100), Duration::from_millis(150)];

pub fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    replace_with_mode(path, content, None, Reach::System)
}

pub fn replace_file_durably(path: &Path, content: &[u8]) -> io::Result<()> {
    replace_with_mode(path, content, None, Reach::Disk)?;
    settle_folders(path.parent());
    Ok(())
}

pub fn replace_file_keeping_mode(path: &Path, content: &[u8]) -> io::Result<()> {
    let mode = if cfg!(unix) { fs::metadata(path).ok().map(|meta| meta.permissions()) } else { None };
    replace_with_mode(path, content, mode, Reach::System)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Reach {
    System,
    Disk,
}

fn replace_with_mode(path: &Path, content: &[u8], mode: Option<fs::Permissions>, reach: Reach) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);
    retrying(|| {
        let file = crate::private_files::written(temporary, content)?;
        if reach == Reach::Disk { reach_disk(&file) } else { Ok(()) }
    })?;
    let swap = || {
        if let Some(mode) = &mode {
            fs::set_permissions(temporary, mode.clone())?;
        }
        retrying(|| fs::rename(temporary, path))
    };
    swap().inspect_err(|_| {
        let _ = fs::remove_file(temporary);
    })
}

pub fn replace_private_file(path: &Path, content: &[u8]) -> io::Result<()> {
    replace_file(path, content)
}

pub fn write_one_of_many(path: &Path, content: &[u8]) -> io::Result<()> {
    retrying(|| hand_to_drive(&crate::private_files::written(path, content)?))
}

pub fn reach_disk(file: &fs::File) -> io::Result<()> {
    file.sync_all().or_else(|error| if cfg!(target_os = "macos") && full_flush_is_unsupported(&error) { hand_to_drive(file) } else { Err(error) })
}

fn full_flush_is_unsupported(error: &io::Error) -> bool {
    const EINVAL: i32 = 22;
    const ENOTTY: i32 = 25;
    const ENOTSUP: i32 = 45;
    const ENOSYS: i32 = 78;
    const EOPNOTSUPP: i32 = 102;
    matches!(error.raw_os_error(), Some(EINVAL | ENOTTY | ENOTSUP | ENOSYS | EOPNOTSUPP))
}

#[cfg(target_os = "macos")]
fn hand_to_drive(file: &fs::File) -> io::Result<()> {
    Ok(rustix::fs::fsync(file)?)
}

#[cfg(not(target_os = "macos"))]
fn hand_to_drive(file: &fs::File) -> io::Result<()> {
    file.sync_all()
}

pub fn settle_folders<'a>(folders: impl IntoIterator<Item = &'a Path>) {
    #[cfg(unix)]
    {
        let mut last = None;
        for folder in folders {
            match fs::File::open(folder).and_then(|open| hand_to_drive(&open).map(|()| open)) {
                Ok(open) => last = Some(open),
                Err(error) => eprintln!("could not settle {}: {error}", folder.display()),
            }
        }
        if let Some(Err(error)) = last.map(|open| reach_disk(&open)) {
            eprintln!("could not settle the last folder: {error}");
        }
    }
    #[cfg(not(unix))]
    let _ = folders;
}

pub fn read_if_there(path: &Path) -> io::Result<Option<String>> {
    let mut content = None;
    retrying(|| match fs::read(path) {
        Ok(bytes) => {
            content = Some(String::from_utf8_lossy(&bytes).into_owned());
            Ok(())
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    })?;
    Ok(content)
}

pub fn rename_file(from: &Path, to: &Path) -> io::Result<()> {
    retrying(|| fs::rename(from, to))
}

pub fn remove_file(path: &Path) -> io::Result<()> {
    retrying(|| match fs::remove_file(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        result => result,
    })
}

fn retrying(mut step: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    let mut waits = RETRY_WAITS.iter();
    loop {
        match step() {
            Err(error) if held_by_another_program(&error) => match waits.next() {
                Some(wait) => thread::sleep(*wait),
                None => return Err(error),
            },
            result => return result,
        }
    }
}

pub fn held_by_another_program(error: &io::Error) -> bool {
    const ERROR_SHARING_VIOLATION: i32 = 32;
    error.kind() == io::ErrorKind::PermissionDenied || error.raw_os_error() == Some(ERROR_SHARING_VIOLATION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_the_file_and_leaves_no_temporary_behind() {
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        fs::write(&path, b"old").unwrap();
        for (replace, content) in [(replace_file as fn(&Path, &[u8]) -> io::Result<()>, &b"new"[..]), (replace_file_durably, &b"kept"[..])] {
            replace(&path, content).unwrap();
            assert_eq!(fs::read(&path).unwrap(), content);
            assert!(!dir.join("history.json.tmp").exists());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_a_drive_that_cannot_flush_fully_gets_the_weaker_flush() {
        const EIO: i32 = 5;
        const ENOSPC: i32 = 28;
        const ENOTSUP: i32 = 45;
        assert!(full_flush_is_unsupported(&io::Error::from_raw_os_error(ENOTSUP)));
        for real in [EIO, ENOSPC] {
            assert!(!full_flush_is_unsupported(&io::Error::from_raw_os_error(real)), "{real}");
        }
    }

    #[test]
    fn a_replacement_that_cannot_be_moved_into_place_keeps_what_was_there() {
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-rename-{}", std::process::id()));
        let path = dir.join("settings.json");
        fs::create_dir_all(&path).unwrap();
        fs::write(path.join("inside"), b"mine").unwrap();
        for replace in [replace_file, replace_file_durably, replace_file_keeping_mode] {
            assert!(replace(&path, b"new").is_err());
            assert_eq!(fs::read(path.join("inside")).unwrap(), b"mine");
            assert!(!dir.join("settings.json.tmp").exists());
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn another_programs_file_keeps_its_mode_and_a_new_one_is_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-mode-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("settings.json");
        let mode = || fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        replace_file_keeping_mode(&path, b"first").unwrap();
        assert_eq!(mode(), 0o600);
        for kept in [0o644, 0o640, 0o600] {
            fs::set_permissions(&path, fs::Permissions::from_mode(kept)).unwrap();
            replace_file_keeping_mode(&path, b"next").unwrap();
            assert_eq!(mode(), kept);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn every_replacement_is_owner_only_even_over_a_readable_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-private-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("local-api.json");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        fs::write(dir.join("local-api.json.tmp"), b"stale").unwrap();
        fs::set_permissions(dir.join("local-api.json.tmp"), fs::Permissions::from_mode(0o644)).unwrap();
        replace_file(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!dir.join("local-api.json.tmp").exists());
        replace_private_file(&dir.join("fresh.json"), b"x").unwrap();
        assert_eq!(fs::metadata(dir.join("fresh.json")).unwrap().permissions().mode() & 0o777, 0o600);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_file_that_cannot_be_read_is_not_taken_for_a_missing_one() {
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-read-{}", std::process::id()));
        fs::create_dir_all(dir.join("folder")).unwrap();
        fs::write(dir.join("note.json"), b"{}").unwrap();
        assert_eq!(read_if_there(&dir.join("note.json")).unwrap().as_deref(), Some("{}"));
        assert_eq!(read_if_there(&dir.join("missing.json")).unwrap(), None);
        assert!(read_if_there(&dir.join("folder")).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn waits_out_a_program_that_holds_the_file_for_a_moment() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-held-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        fs::write(&path, b"old").unwrap();
        let held = fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
        let release = thread::spawn(move || {
            thread::sleep(Duration::from_millis(80));
            drop(held);
        });
        replace_file(&path, b"new").unwrap();
        release.join().unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        fs::remove_dir_all(&dir).unwrap();
    }
}
