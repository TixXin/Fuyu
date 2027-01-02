use std::{
    fs::File,
    io::Result as IoResult,
    os::unix::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::Once,
};

static HANDLER: Once = Once::new();

extern "C" fn woken(_signal: libc::c_int) {}

pub struct Thread(libc::pthread_t);

unsafe impl Send for Thread {}

impl Thread {
    pub fn current() -> Option<Self> {
        HANDLER.call_once(|| unsafe {
            let mut action: libc::sigaction = std::mem::zeroed();
            libc::sigemptyset(&mut action.sa_mask);
            action.sa_sigaction = woken as *const () as libc::sighandler_t;
            libc::sigaction(libc::SIGUSR2, &action, std::ptr::null_mut());
        });
        Some(Self(unsafe { libc::pthread_self() }))
    }

    pub fn interrupt(&self) {
        unsafe { libc::pthread_kill(self.0, libc::SIGUSR2) };
    }
}

#[cfg(target_os = "macos")]
pub fn random(bytes: &mut [u8]) -> bool {
    if !bytes.is_empty() {
        unsafe { libc::arc4random_buf(bytes.as_mut_ptr().cast(), bytes.len()) };
    }
    true
}

#[cfg(not(target_os = "macos"))]
pub fn random(bytes: &mut [u8]) -> bool {
    use std::io::Read;
    File::open("/dev/urandom")
        .and_then(|mut source| source.read_exact(bytes))
        .is_ok()
}

pub fn unlink(place: &Path) -> IoResult<()> {
    std::fs::remove_file(place)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Identity {
    volume: u64,
    file: u64,
}

pub fn identity(place: &Path) -> IoResult<Identity> {
    let found = std::fs::symlink_metadata(place)?;
    Ok(Identity {
        volume: found.dev(),
        file: found.ino(),
    })
}

#[cfg(target_os = "macos")]
pub fn target_identity(place: &Path) -> IoResult<Identity> {
    let found = std::fs::metadata(place)?;
    Ok(Identity {
        volume: found.dev(),
        file: found.ino(),
    })
}

#[cfg(target_os = "macos")]
pub fn is_link(place: &Path) -> bool {
    place.is_symlink()
}

#[cfg(target_os = "macos")]
pub fn place_of(file: &File) -> IoResult<PathBuf> {
    use std::os::{fd::AsRawFd, unix::ffi::OsStringExt};
    let mut name = vec![0u8; libc::PATH_MAX as usize];
    let done = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETPATH, name.as_mut_ptr()) };
    if done == -1 {
        return Err(std::io::Error::last_os_error());
    }
    name.truncate(
        name.iter()
            .position(|byte| *byte == 0)
            .unwrap_or(name.len()),
    );
    Ok(PathBuf::from(std::ffi::OsString::from_vec(name)))
}

#[cfg(not(target_os = "macos"))]
pub fn place_of(file: &File) -> IoResult<PathBuf> {
    use std::os::fd::AsRawFd;
    std::fs::read_link(format!("/proc/self/fd/{}", file.as_raw_fd()))
}

#[cfg(test)]
mod tests {
    use std::{
        sync::{Arc, Mutex, mpsc},
        time::{Duration, Instant},
    };

    use super::*;

    #[test]
    fn random_fills_bytes_and_accepts_empty() {
        assert!(random(&mut []));
        let mut bytes = [0u8; 32];
        assert!(random(&mut bytes));
        assert!(bytes.iter().any(|byte| *byte != 0));
    }

    #[test]
    fn unlink_removes_a_directory_symlink_without_removing_its_target() {
        let folder = tempfile::tempdir().unwrap();
        let target = folder.path().join("target");
        let link = folder.path().join("link");
        std::fs::create_dir(&target).unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        assert_ne!(identity(&link).unwrap(), identity(&target).unwrap());
        unlink(&link).unwrap();
        assert!(link.symlink_metadata().is_err());
        assert!(target.is_dir());
    }

    #[test]
    fn place_of_resolves_canonical_path_with_spaces_and_chinese() {
        let folder = tempfile::tempdir().unwrap();
        let dir = folder.path().join("中文 目录");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("note file.txt");
        std::fs::write(&path, "ok").unwrap();
        let file = File::open(&path).unwrap();
        assert_eq!(place_of(&file).unwrap(), path.canonicalize().unwrap());
    }

    #[test]
    fn interrupt_wakes_a_thread_blocked_in_a_read() {
        let mut fds = [0 as libc::c_int; 2];
        assert_eq!(unsafe { libc::pipe(fds.as_mut_ptr()) }, 0);
        let (read_fd, write_fd) = (fds[0], fds[1]);
        let slot = Arc::new(Mutex::new(None::<Thread>));
        let worker_slot = Arc::clone(&slot);
        let (ready_tx, ready_rx) = mpsc::channel();
        let worker = std::thread::spawn(move || {
            *worker_slot.lock().unwrap() = Thread::current();
            ready_tx.send(()).unwrap();
            let mut byte = 0u8;
            let n = unsafe { libc::read(read_fd, (&mut byte as *mut u8).cast(), 1) };
            let err = std::io::Error::last_os_error();
            worker_slot.lock().unwrap().take();
            (n, err.raw_os_error())
        });
        ready_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        let began = Instant::now();
        while began.elapsed() < Duration::from_secs(2) {
            let guard = slot.lock().unwrap();
            let Some(thread) = guard.as_ref() else {
                break;
            };
            thread.interrupt();
            drop(guard);
            std::thread::sleep(Duration::from_millis(10));
        }
        if slot.lock().unwrap().is_some() {
            let byte = 0u8;
            unsafe { libc::write(write_fd, (&byte as *const u8).cast(), 1) };
        }
        let (n, errno) = worker.join().unwrap();
        unsafe {
            libc::close(read_fd);
            libc::close(write_fd);
        }
        assert_eq!(n, -1);
        assert_eq!(errno, Some(libc::EINTR));
    }
}
