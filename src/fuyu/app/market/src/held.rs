use std::{
    fs::{File, TryLockError},
    time::{Duration, Instant},
};

const LINGERS: Duration = Duration::from_millis(500);

pub fn hold(file: &File) -> Result<(), TryLockError> {
    let since = Instant::now();
    loop {
        match file.try_lock() {
            Err(TryLockError::WouldBlock) if cfg!(target_os = "macos") && since.elapsed() < LINGERS => {
                std::thread::sleep(Duration::from_millis(5));
            }
            result => return result,
        }
    }
}
