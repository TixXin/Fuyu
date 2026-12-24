use std::{
    fs::File,
    io::{Read, Result as IoResult},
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
            action.sa_sigaction = woken as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigaction(libc::SIGUSR2, &action, std::ptr::null_mut());
        });
        Some(Self(unsafe { libc::pthread_self() }))
    }

    pub fn interrupt(&self) {
        unsafe { libc::pthread_kill(self.0, libc::SIGUSR2) };
    }
}

pub fn random(bytes: &mut [u8]) -> bool {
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
