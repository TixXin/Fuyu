use std::{fs, io, path::Path, thread, time::Duration};

const RETRY_WAITS: [Duration; 3] = [Duration::from_millis(50), Duration::from_millis(100), Duration::from_millis(150)];

pub fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    replace_with(path, |temporary| fs::write(temporary, content))
}

pub fn replace_private_file(path: &Path, content: &[u8]) -> io::Result<()> {
    replace_with(path, |temporary| crate::private_files::write(temporary, content))
}

fn replace_with(path: &Path, mut write: impl FnMut(&Path) -> io::Result<()>) -> io::Result<()> {
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = Path::new(&temporary);
    retrying(|| write(temporary))?;
    retrying(|| fs::rename(temporary, path)).inspect_err(|_| {
        let _ = fs::remove_file(temporary);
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

fn held_by_another_program(error: &io::Error) -> bool {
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
        replace_file(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert!(!dir.join("history.json.tmp").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_private_replacement_is_owner_only_even_over_a_readable_file() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("fuyu-fs-write-private-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("local-api.json");
        fs::write(&path, b"old").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
        fs::write(dir.join("local-api.json.tmp"), b"stale").unwrap();
        fs::set_permissions(dir.join("local-api.json.tmp"), fs::Permissions::from_mode(0o644)).unwrap();
        replace_private_file(&path, b"new").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"new");
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        assert!(!dir.join("local-api.json.tmp").exists());
        replace_private_file(&dir.join("fresh.json"), b"x").unwrap();
        assert_eq!(fs::metadata(dir.join("fresh.json")).unwrap().permissions().mode() & 0o777, 0o600);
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
