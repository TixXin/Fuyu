use std::ffi::{CString, c_char, c_int, c_void};
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::Duration;

const EVFILT_READ: i16 = -1;
const EVFILT_VNODE: i16 = -4;
const EV_ADD: u16 = 0x0001;
const EV_CLEAR: u16 = 0x0020;
const NOTE_DELETE: u32 = 0x0001;
const NOTE_WRITE: u32 = 0x0002;
const NOTE_RENAME: u32 = 0x0020;
const NOTE_REVOKE: u32 = 0x0040;
const O_NOFOLLOW: c_int = 0x0100;
const O_EVTONLY: c_int = 0x8000;
const O_CLOEXEC: c_int = 0x0100_0000;
const F_SETFD: c_int = 2;
const FD_CLOEXEC: c_int = 1;
const EINTR: i32 = 4;

#[repr(C, packed(4))]
#[derive(Clone, Copy)]
struct Kevent {
    ident: usize,
    filter: i16,
    flags: u16,
    fflags: u32,
    data: isize,
    udata: *mut c_void,
}

const _: () = assert!(size_of::<Kevent>() == 32);

#[repr(C)]
struct Timespec {
    seconds: i64,
    nanoseconds: i64,
}

unsafe extern "C" {
    fn kqueue() -> c_int;
    fn kevent(
        kq: c_int,
        changelist: *const Kevent,
        nchanges: c_int,
        eventlist: *mut Kevent,
        nevents: c_int,
        timeout: *const Timespec,
    ) -> c_int;
    fn open(path: *const c_char, oflag: c_int, ...) -> c_int;
    fn fcntl(fd: c_int, cmd: c_int, ...) -> c_int;
    fn close(fd: c_int) -> c_int;
}

pub(super) struct Watch {
    kq: c_int,
    dir_fd: c_int,
}

impl Watch {
    pub(super) fn open(listener_fd: c_int, dir: &Path) -> Option<Self> {
        let raw = CString::new(dir.as_os_str().as_bytes()).ok()?;
        let dir_fd = unsafe { open(raw.as_ptr(), O_EVTONLY | O_NOFOLLOW | O_CLOEXEC) };
        if dir_fd < 0 {
            return None;
        }
        let kq = unsafe { kqueue() };
        if kq < 0 {
            unsafe { close(dir_fd) };
            return None;
        }
        unsafe { fcntl(kq, F_SETFD, FD_CLOEXEC) };
        let changes = [
            Kevent {
                ident: listener_fd as usize,
                filter: EVFILT_READ,
                flags: EV_ADD,
                fflags: 0,
                data: 0,
                udata: null_mut(),
            },
            Kevent {
                ident: dir_fd as usize,
                filter: EVFILT_VNODE,
                flags: EV_ADD | EV_CLEAR,
                fflags: NOTE_DELETE | NOTE_WRITE | NOTE_RENAME | NOTE_REVOKE,
                data: 0,
                udata: null_mut(),
            },
        ];
        if unsafe { kevent(kq, changes.as_ptr(), 2, null_mut(), 0, null()) } < 0 {
            unsafe {
                close(dir_fd);
                close(kq);
            }
            return None;
        }
        Some(Self { kq, dir_fd })
    }

    pub(super) fn wait(&self, limit: Option<Duration>) -> io::Result<()> {
        let limit = limit.map(|limit| Timespec { seconds: limit.as_secs() as i64, nanoseconds: limit.subsec_nanos().into() });
        let limit = limit.as_ref().map_or(null(), |limit| &raw const *limit);
        let mut event = Kevent { ident: 0, filter: 0, flags: 0, fflags: 0, data: 0, udata: null_mut() };
        let count = unsafe { kevent(self.kq, null(), 0, &raw mut event, 1, limit) };
        if count < 0 {
            let err = io::Error::last_os_error();
            if err.raw_os_error() == Some(EINTR) {
                return Ok(());
            }
            return Err(err);
        }
        Ok(())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            close(self.dir_fd);
            close(self.kq);
        }
    }
}
