use std::{fs::File, io::Read, io::Result as IoResult, path::Path, sync::Once};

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
