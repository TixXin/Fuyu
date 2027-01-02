use std::{
    fs::{File, TryLockError},
    time::{Duration, Instant},
};

const LINGERS: Duration = Duration::from_millis(500);

pub fn hold(file: &File) -> Result<(), TryLockError> {
    let since = Instant::now();
    loop {
        match file.try_lock() {
            Err(TryLockError::WouldBlock)
                if cfg!(target_os = "macos") && since.elapsed() < LINGERS =>
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::OpenOptions;

    use super::*;
    use crate::test_dir::TestDir;

    fn open_lock(dir: &TestDir) -> File {
        OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(dir.join("guard.lock"))
            .unwrap()
    }

    #[test]
    fn a_held_file_refuses_another_and_yields_once_dropped() {
        let dir = TestDir::new("held-lock");
        let first = open_lock(&dir);
        let second = open_lock(&dir);
        hold(&first).unwrap();
        assert!(matches!(hold(&second), Err(TryLockError::WouldBlock)));
        drop(first);
        hold(&second).unwrap();
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_lock_let_go_shortly_after_is_not_mistaken_for_busy() {
        let dir = TestDir::new("held-linger");
        let first = open_lock(&dir);
        let second = open_lock(&dir);
        hold(&first).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            drop(first);
        });
        hold(&second).unwrap();
        release.join().unwrap();
    }
}
